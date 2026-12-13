//! Covers `(tinc.field).boxed`: a message field held behind a `Box`.

use http_body_util::BodyExt;
use prost::Message;
use tinc::TincService;
use tower::Service;

mod pb {
    #![allow(clippy::all)]
    tinc::include_proto!("boxed");
}

fn payload(name: &str) -> pb::Payload {
    pb::Payload {
        name: name.to_owned(),
        values: vec![1, 2, 3],
    }
}

/// The struct literal only builds when exactly the annotated fields are boxed.
fn holder() -> pb::Holder {
    pb::Holder {
        payload: Some(Box::new(payload("payload"))),
        maybe: Some(Box::new(payload("maybe"))),
        pick: Some(pb::holder::Pick::Big(Box::new(payload("big")))),
        plain: Some(payload("plain")),
    }
}

fn holder_json() -> serde_json::Value {
    let payload = |name: &str| serde_json::json!({ "name": name, "values": [1, 2, 3] });
    serde_json::json!({
        "payload": payload("payload"),
        "maybe": payload("maybe"),
        "pick": { "big": payload("big") },
        "plain": payload("plain"),
    })
}

struct Svc {}

#[tonic::async_trait]
impl pb::boxed_service_server::BoxedService for Svc {
    async fn echo(
        &self,
        request: tonic::Request<pb::Holder>,
    ) -> tonic::Result<tonic::Response<pb::Holder>> {
        Ok(request.into_inner().into())
    }
}

#[test]
fn test_boxed_protobuf_round_trip() {
    let holder = holder();
    let decoded = pb::Holder::decode(holder.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, holder);

    let label = pb::Holder {
        pick: Some(pb::holder::Pick::Label("small".to_owned())),
        ..holder
    };
    assert_eq!(
        pb::Holder::decode(label.encode_to_vec().as_slice()).unwrap(),
        label
    );
}

#[test]
fn test_boxed_json_is_unchanged() {
    assert_eq!(serde_json::to_value(holder()).unwrap(), holder_json());
    let read: pb::Holder =
        tinc::json::from_slice(&serde_json::to_vec(&holder_json()).unwrap()).unwrap();
    assert_eq!(read, holder());
}

#[tokio::test]
async fn test_boxed_grpc_and_rest() {
    let mut client = pb::boxed_service_client::BoxedServiceClient::new(
        pb::boxed_service_server::BoxedServiceServer::new(Svc {}),
    );
    assert_eq!(client.echo(holder()).await.unwrap().into_inner(), holder());

    let mut router = pb::boxed_service_tinc::BoxedServiceTinc::new(Svc {}).into_router();
    let request = http::Request::builder()
        .uri("/boxed")
        .method("POST")
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(http_body_util::Full::new(bytes::Bytes::from(
            serde_json::to_vec(&holder_json()).unwrap(),
        )))
        .unwrap();
    let response = router.call(request).await.unwrap();
    assert_eq!(response.status(), http::StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        holder_json()
    );
}

#[test]
fn test_boxed_on_a_scalar_is_refused() {
    let dir = std::env::temp_dir().join(format!("tinc-boxed-scalar-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("scalar.proto"),
        r#"syntax = "proto3";
package scalar;
import "tinc/annotations.proto";
message Counted {
  int32 count = 1 [(tinc.field).boxed = true];
}
"#,
    )
    .unwrap();
    let error = tinc_build::Config::new_with_out_dir(tinc_build::Mode::Prost, &dir)
        .compile_protos_with_protox(&["scalar.proto"], &[&dir])
        .unwrap_err();
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        format!("{error:#}")
            .contains("`(tinc.field).boxed` is only valid on singular message fields"),
        "{error:#}"
    );
}
