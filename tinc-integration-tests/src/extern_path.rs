//! Covers `Config::extern_path`: `extern_user` takes the types of `extern_part` from another
//! module, as a crate takes the types another crate generated, and writes none of its own.

use http_body_util::BodyExt;
use tinc::TincService;
use tower::Service;

pub mod part {
    #![allow(clippy::all)]
    tinc::include_proto!("extern_part");
}

mod user {
    #![allow(clippy::all)]
    include!(concat!(env!("OUT_DIR"), "/extern_user/extern_user.rs"));
}

const USER: &str = include_str!(concat!(env!("OUT_DIR"), "/extern_user/extern_user.rs"));
const ROOT: &str = include_str!(concat!(env!("OUT_DIR"), "/extern_user/___root_module.rs"));

struct Svc;

#[tonic::async_trait]
impl user::user_service_server::UserService for Svc {
    async fn get(
        &self,
        request: tonic::Request<user::GetRequest>,
    ) -> tonic::Result<tonic::Response<user::Whole>> {
        let part = request.into_inner().part;
        Ok(user::Whole {
            part,
            extra: vec!["x".into()],
            parts: part.into_iter().collect(),
        }
        .into())
    }
}

#[test]
fn the_extern_package_is_neither_generated_nor_included() {
    assert!(USER.contains("crate::extern_path::part::Part"));
    assert!(!USER.contains("pub struct Part"));
    assert!(!ROOT.contains("extern_part"));
    let out = std::path::Path::new(env!("OUT_DIR")).join("extern_user");
    assert!(!out.join("extern_part.rs").exists());
}

#[test]
fn a_message_holds_the_extern_type() {
    let whole = user::Whole {
        part: Some(part::Part {
            online: 3,
            until: None,
            kind: part::Kind::One.into(),
        }),
        extra: Vec::new(),
        parts: Vec::new(),
    };
    let encoded = prost::Message::encode_to_vec(&whole);
    let decoded: user::Whole = prost::Message::decode(encoded.as_slice()).unwrap();
    assert_eq!(decoded, whole);
}

#[tokio::test]
async fn rest_flattens_and_validates_the_extern_type() {
    let mut router = user::user_service_tinc::UserServiceTinc::new(Svc).into_router();
    let request = http::Request::builder()
        .uri("/whole")
        .method("POST")
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(http_body_util::Full::new(bytes::Bytes::from_static(
            br#"{ "part": { "online": 2, "until": 9, "kind": "one" } }"#,
        )))
        .unwrap();
    let response = router.call(request).await.unwrap();
    assert_eq!(response.status(), http::StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "online": 2,
            "until": 9,
            "kind": "one",
            "extra": ["x"],
            "parts": [{ "online": 2, "until": 9, "kind": "one" }],
        })
    );

    let request = http::Request::builder()
        .uri("/whole")
        .method("POST")
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(http_body_util::Full::new(bytes::Bytes::from_static(
            br#"{ "part": { "online": "many", "kind": "one" } }"#,
        )))
        .unwrap();
    let response = router.call(request).await.unwrap();
    assert_eq!(response.status(), http::StatusCode::BAD_REQUEST);
}

#[test]
fn the_openapi_document_describes_the_extern_type() {
    let schema =
        serde_json::to_value(user::user_service_tinc::UserServiceTinc::new(Svc).openapi_schema())
            .unwrap();
    let schemas = &schema["components"]["schemas"];
    assert!(schemas.get("extern_part.Part").is_some(), "{schemas:#}");
    assert!(schemas.get("extern_part.Kind").is_some(), "{schemas:#}");
    // The flattened part has no key of its own in the JSON, so it is not required by name.
    let required = &schemas["extern_user.Whole"]["required"];
    assert_eq!(
        required,
        &serde_json::json!(["extra", "parts"]),
        "{schemas:#}"
    );
}
