//! Covers `(tinc.field).typed`: a `bytes` field that holds a Rust value.

use std::collections::BTreeMap;

use http_body_util::BodyExt;
use prost::Message;
use tinc::TincService;
use tower::Service;

mod pb {
    #![allow(clippy::all)]
    tinc::include_proto!("typed_bytes");
}

/// `f32` keeps this type from being `Eq`, so the generated messages must not
/// derive `Eq` or `Hash`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Inventory {
    pub items: BTreeMap<String, u32>,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Note {
    Text { body: String },
    Empty,
}

fn inventory() -> Inventory {
    Inventory {
        items: BTreeMap::from([("lantern".to_owned(), 2), ("rope".to_owned(), 1)]),
        weight: 3.5,
    }
}

fn request() -> pb::StoreRequest {
    pb::StoreRequest {
        inventory: Some(inventory().into()),
        note: Some(
            Note::Text {
                body: "fragile".to_owned(),
            }
            .into(),
        ),
        owner: "wisp".to_owned(),
    }
}

struct Svc {}

#[tonic::async_trait]
impl pb::inventory_service_server::InventoryService for Svc {
    async fn store(
        &self,
        request: tonic::Request<pb::StoreRequest>,
    ) -> tonic::Result<tonic::Response<pb::StoreReply>> {
        let inventory = request.into_inner().inventory;
        let count = inventory
            .as_deref()
            .map_or(0, |inventory| inventory.items.values().sum());
        Ok(pb::StoreReply { inventory, count }.into())
    }

    async fn arrange(
        &self,
        request: tonic::Request<pb::Shelf>,
    ) -> tonic::Result<tonic::Response<pb::Shelf>> {
        Ok(request.into_inner().into())
    }
}

#[test]
fn test_typed_bytes_protobuf_round_trip() {
    let request = request();
    let encoded = request.encode_to_vec();

    assert_eq!(
        pb::StoreRequest::decode(encoded.as_slice()).unwrap(),
        request
    );
    // The second encode reuses the bytes the first one made.
    assert_eq!(request.encode_to_vec(), encoded);
}

#[test]
fn test_typed_bytes_wire_format_is_bytes() {
    let encoded = request().encode_to_vec();
    let wire = pb::StoreRequestWire::decode(encoded.as_slice()).unwrap();

    assert_eq!(wire.inventory, serde_json::to_vec(&inventory()).unwrap());
    assert_eq!(
        wire.note.as_deref(),
        Some(br#"{"kind":"text","body":"fragile"}"#.as_slice())
    );
    assert_eq!(wire.owner, "wisp");

    // And the other way: plain bytes written by any client decode into the type.
    let decoded = pb::StoreRequest::decode(wire.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, request());
}

#[test]
fn test_typed_bytes_absent_on_the_wire_is_none() {
    let encoded = pb::StoreRequestWire {
        owner: "wisp".to_owned(),
        ..Default::default()
    }
    .encode_to_vec();
    let decoded = pb::StoreRequest::decode(encoded.as_slice()).unwrap();

    assert_eq!(decoded.inventory, None);
    assert_eq!(decoded.note, None);
}

#[test]
fn test_typed_bytes_mutation_reencodes() {
    let mut request = request();
    request.encode_to_vec();
    request
        .inventory
        .as_mut()
        .unwrap()
        .items
        .insert("map".to_owned(), 1);

    let decoded = pb::StoreRequest::decode(request.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded.inventory.unwrap().items["map"], 1);
}

#[test]
fn test_typed_bytes_invalid_bytes_fail_to_decode() {
    let encoded = pb::StoreRequestWire {
        inventory: b"not json".to_vec(),
        ..Default::default()
    }
    .encode_to_vec();
    let error = pb::StoreRequest::decode(encoded.as_slice())
        .unwrap_err()
        .to_string();

    assert!(error.contains("StoreRequest.inventory"), "{error}");
    assert!(error.contains("Inventory"), "{error}");
}

#[test]
fn test_typed_bytes_serializes_as_embedded_json() {
    assert_eq!(
        serde_json::to_value(request()).unwrap(),
        serde_json::json!({
            "inventory": { "items": { "lantern": 2, "rope": 1 }, "weight": 3.5 },
            "note": { "kind": "text", "body": "fragile" },
            "owner": "wisp",
        })
    );
}

#[tokio::test]
async fn test_typed_bytes_grpc() {
    let mut client = pb::inventory_service_client::InventoryServiceClient::new(
        pb::inventory_service_server::InventoryServiceServer::new(Svc {}),
    );

    let reply = client.store(request()).await.unwrap().into_inner();
    assert_eq!(reply.inventory.as_deref(), Some(&inventory()));
    assert_eq!(reply.count, 3);

    let shelf = pb::Shelf {
        requests: vec![request()],
        pick: Some(pb::shelf::Pick::Reply(reply.clone())),
    };
    assert_eq!(
        client.arrange(shelf.clone()).await.unwrap().into_inner(),
        shelf
    );
}

async fn post(body: serde_json::Value) -> (http::StatusCode, serde_json::Value) {
    let mut client = pb::inventory_service_tinc::InventoryServiceTinc::new(Svc {}).into_router();

    let req = http::Request::builder()
        .uri("/inventory")
        .method("POST")
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(http_body_util::Full::new(bytes::Bytes::from(
            serde_json::to_vec(&body).unwrap(),
        )))
        .unwrap();

    let resp = client.call(req).await.unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn test_typed_bytes_rest_round_trip() {
    let (status, body) = post(serde_json::json!({
        "inventory": { "items": { "lantern": 2, "rope": 1 }, "weight": 3.5 },
        "note": { "kind": "empty" },
        "owner": "wisp",
    }))
    .await;

    assert_eq!(status, http::StatusCode::OK, "{body}");
    assert_eq!(
        body,
        serde_json::json!({
            "inventory": { "items": { "lantern": 2, "rope": 1 }, "weight": 3.5 },
            "count": 3,
        })
    );
}

#[tokio::test]
async fn test_typed_bytes_rest_nullable() {
    let (status, body) = post(serde_json::json!({
        "inventory": { "items": {}, "weight": 0.0 },
        "note": null,
        "owner": "wisp",
    }))
    .await;
    assert_eq!(status, http::StatusCode::OK, "{body}");

    let (status, body) = post(serde_json::json!({
        "inventory": { "items": {}, "weight": 0.0 },
        "owner": "wisp",
    }))
    .await;
    assert_eq!(status, http::StatusCode::OK, "{body}");
}

#[tokio::test]
async fn test_typed_bytes_rest_required() {
    let (status, body) = post(serde_json::json!({ "owner": "wisp" })).await;
    assert_eq!(status, http::StatusCode::BAD_REQUEST);
    insta::assert_json_snapshot!(body);

    let (status, body) = post(serde_json::json!({ "inventory": null, "owner": "wisp" })).await;
    assert_eq!(status, http::StatusCode::BAD_REQUEST);
    insta::assert_json_snapshot!(body);

    let (status, body) = post(serde_json::json!({
        "inventory": { "items": "none", "weight": 0.0 },
        "owner": "wisp",
    }))
    .await;
    assert_eq!(status, http::StatusCode::BAD_REQUEST);
    insta::assert_json_snapshot!(body);
}

#[test]
fn test_typed_bytes_json_without_a_server() {
    let read: pb::StoreRequest = tinc::json::from_slice(
        &serde_json::to_vec(&serde_json::json!({
            "inventory": { "items": { "lantern": 2, "rope": 1 }, "weight": 3.5 },
            "note": { "kind": "text", "body": "fragile" },
            "owner": "wisp",
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(read, request());

    let error = tinc::json::from_str::<pb::StoreRequest>(r#"{"owner": "wisp"}"#).unwrap_err();
    assert_eq!(
        error.to_string(),
        "invalid message: `inventory`: missing field"
    );
}

#[test]
fn test_typed_bytes_openapi() {
    let svc = pb::inventory_service_tinc::InventoryServiceTinc::new(Svc {});
    let schema = serde_json::to_value(svc.openapi_schema()).unwrap();
    let request = "/components/schemas/typed_bytes.StoreRequest";

    assert_eq!(
        schema.pointer(&format!("{request}/properties/inventory/type")),
        Some(&serde_json::json!([
            "null", "boolean", "object", "array", "number", "string"
        ])),
        "a typed field without json_schema_ref is a free form JSON value, not base64",
    );
    assert_eq!(
        schema.pointer(&format!("{request}/properties/note/oneOf/1/$ref")),
        Some(&serde_json::json!("#/components/schemas/Note")),
    );
    assert_eq!(
        schema.pointer(&format!("{request}/required")),
        Some(&serde_json::json!(["inventory", "owner"])),
    );

    insta::assert_json_snapshot!(schema);
}
