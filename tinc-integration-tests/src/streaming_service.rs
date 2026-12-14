use std::pin::Pin;
use std::time::Duration;

use http_body_util::BodyExt;
use tinc::TincService;
use tokio_stream::Stream;
use tower::Service;

mod pb {
    #![allow(clippy::all)]
    tinc::include_proto!("streaming_service");
}

type DynStream<T> = Pin<Box<dyn Stream<Item = Result<T, tonic::Status>> + Send + 'static>>;

struct Svc {
    bad_event_kind: bool,
}

impl Default for Svc {
    fn default() -> Self {
        Self {
            bad_event_kind: false,
        }
    }
}

#[tonic::async_trait]
impl pb::streaming_service_server::StreamingService for Svc {
    type TickStream = DynStream<pb::TickEvent>;
    async fn tick(
        &self,
        _request: tonic::Request<pb::TickRequest>,
    ) -> tonic::Result<tonic::Response<Self::TickStream>> {
        let stream = tokio_stream::iter(vec![
            Ok(pb::TickEvent { seq: 0 }),
            Ok(pb::TickEvent { seq: 1 }),
            Ok(pb::TickEvent { seq: 2 }),
        ]);
        Ok(tonic::Response::new(Box::pin(stream)))
    }

    type BoomStream = DynStream<pb::TickEvent>;
    async fn boom(
        &self,
        _request: tonic::Request<pb::TickRequest>,
    ) -> tonic::Result<tonic::Response<Self::BoomStream>> {
        let stream = tokio_stream::iter(vec![
            Ok(pb::TickEvent { seq: 0 }),
            Err(tonic::Status::internal("boom")),
        ]);
        Ok(tonic::Response::new(Box::pin(stream)))
    }

    type NotifyStream = DynStream<pb::NotifyEvent>;
    async fn notify(
        &self,
        _request: tonic::Request<pb::TickRequest>,
    ) -> tonic::Result<tonic::Response<Self::NotifyStream>> {
        let items = if self.bad_event_kind {
            vec![Ok(pb::NotifyEvent {
                seq: 1,
                kind: "bad\nevent".into(),
                body: "a".into(),
            })]
        } else {
            vec![
                Ok(pb::NotifyEvent {
                    seq: 1,
                    kind: "created".into(),
                    body: "a".into(),
                }),
                Ok(pb::NotifyEvent {
                    seq: 2,
                    kind: "updated".into(),
                    body: "b".into(),
                }),
            ]
        };
        let stream = tokio_stream::iter(items);
        Ok(tonic::Response::new(Box::pin(stream)))
    }

    type IdleStream = DynStream<pb::TickEvent>;
    async fn idle(
        &self,
        _request: tonic::Request<pb::TickRequest>,
    ) -> tonic::Result<tonic::Response<Self::IdleStream>> {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let _ = tx.send(Ok(pb::TickEvent { seq: 99 })).await;
        });
        let stream = tokio_stream::wrappers::ReceiverStream::new(rx);
        Ok(tonic::Response::new(Box::pin(stream)))
    }
}

async fn post_collect_with(svc: Svc, path: &str) -> http::Response<bytes::Bytes> {
    let mut router = pb::streaming_service_tinc::StreamingServiceTinc::new(svc).into_router();
    let req = http::Request::builder()
        .uri(path)
        .method("POST")
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(http_body_util::Full::new(bytes::Bytes::from_static(
            br#"{"count":3}"#,
        )))
        .unwrap();
    let resp = router.call(req).await.unwrap();
    let (parts, body) = resp.into_parts();
    let body = body.collect().await.unwrap().to_bytes();
    http::Response::from_parts(parts, body)
}

async fn post_collect(path: &str) -> http::Response<bytes::Bytes> {
    post_collect_with(Svc::default(), path).await
}

#[tokio::test]
async fn test_streaming_rest_wire_format() {
    let resp = post_collect("/tick").await;

    assert_eq!(
        resp.headers()
            .get(http::header::CONTENT_TYPE)
            .map(|h| h.as_bytes()),
        Some(&b"text/event-stream"[..])
    );
    assert_eq!(
        resp.headers()
            .get(http::header::CACHE_CONTROL)
            .map(|h| h.as_bytes()),
        Some(&b"no-cache"[..])
    );
    assert_eq!(
        resp.headers()
            .get("x-accel-buffering")
            .map(|h| h.as_bytes()),
        Some(&b"no"[..])
    );

    assert_eq!(
        resp.body().as_ref(),
        b"data: {\"seq\":0}\n\ndata: {\"seq\":1}\n\ndata: {\"seq\":2}\n\n"
    );
}

#[tokio::test]
async fn test_streaming_rest_mid_stream_error() {
    let resp = post_collect("/boom").await;
    let body = resp.body();

    let prefix = b"data: {\"seq\":0}\n\nevent: error\ndata: ";
    assert!(
        body.starts_with(prefix),
        "unexpected prefix: {:?}",
        std::str::from_utf8(body).unwrap_or("<non-utf8>")
    );
    assert!(body.ends_with(b"\n\n"));

    let json_tail = &body[prefix.len()..body.len() - 2];
    let payload: serde_json::Value = serde_json::from_slice(json_tail).expect("valid json tail");
    assert_eq!(payload["code"], serde_json::json!("500"));
    assert_eq!(payload["message"], serde_json::json!("boom"));
}

#[tokio::test]
async fn test_streaming_rest_event_metadata() {
    let resp = post_collect("/notify").await;
    let body = resp.body();

    let expected = b"retry: 2000\n\n\
        event: created\nid: 1\ndata: {\"seq\":1,\"kind\":\"created\",\"body\":\"a\"}\n\n\
        event: updated\nid: 2\ndata: {\"seq\":2,\"kind\":\"updated\",\"body\":\"b\"}\n\n";
    assert_eq!(
        body.as_ref(),
        expected.as_ref(),
        "got: {}",
        String::from_utf8_lossy(body),
    );
}

#[tokio::test]
async fn test_streaming_rest_keep_alive() {
    let resp = post_collect("/idle").await;
    let body = resp.body();
    assert!(
        body.windows(b": tinc-keepalive\n\n".len())
            .any(|w| w == b": tinc-keepalive\n\n"),
        "expected at least one keep-alive frame in body, got: {}",
        String::from_utf8_lossy(body),
    );
    assert!(
        body.windows(b"data: {\"seq\":99}\n\n".len())
            .any(|w| w == b"data: {\"seq\":99}\n\n"),
        "expected the trailing data event, got: {}",
        String::from_utf8_lossy(body),
    );
}

#[tokio::test]
async fn test_streaming_rest_event_newline_rejected_without_panic() {
    let resp = post_collect_with(
        Svc {
            bad_event_kind: true,
        },
        "/notify",
    )
    .await;
    let body = resp.body();
    assert!(
        !body
            .windows(b"event: bad".len())
            .any(|w| w == b"event: bad"),
        "expected invalid event to be rejected, got: {}",
        String::from_utf8_lossy(body),
    );
}

#[test]
fn test_streaming_service_rest_schema() {
    let svc = pb::streaming_service_tinc::StreamingServiceTinc::new(Svc::default());
    insta::assert_json_snapshot!(svc.openapi_schema());
}
