//! Covers `Config::build_client`, `Config::build_server`, `Config::build_rest` and
//! `Config::build_transport`. `build.rs` generates `simple_service` once with only the
//! client, once with only the server and once with the server but not its REST routes,
//! all without transport code.

mod full {
    #![allow(clippy::all)]
    tinc::include_proto!("simple_service");
}

mod client_only {
    #![allow(clippy::all)]
    include!(concat!(env!("OUT_DIR"), "/client_only/simple_service.rs"));
}

mod server_only {
    #![allow(clippy::all)]
    include!(concat!(env!("OUT_DIR"), "/server_only/simple_service.rs"));
}

mod server_without_rest {
    #![allow(clippy::all)]
    include!(concat!(
        env!("OUT_DIR"),
        "/server_without_rest/simple_service.rs"
    ));
}

const CLIENT_ONLY: &str = include_str!(concat!(env!("OUT_DIR"), "/client_only/simple_service.rs"));
const SERVER_ONLY: &str = include_str!(concat!(env!("OUT_DIR"), "/server_only/simple_service.rs"));
const SERVER_WITHOUT_REST: &str = include_str!(concat!(
    env!("OUT_DIR"),
    "/server_without_rest/simple_service.rs"
));
const FULL: &str = include_str!(concat!(env!("OUT_DIR"), "/simple_service.rs"));

struct Svc {}

#[tonic::async_trait]
impl server_only::simple_service_server::SimpleService for Svc {
    async fn ping(
        &self,
        request: tonic::Request<server_only::PingRequest>,
    ) -> tonic::Result<tonic::Response<server_only::PingResponse>> {
        Ok(server_only::PingResponse {
            result: format!("{} - pong", request.get_ref().arg),
        }
        .into())
    }
}

#[tonic::async_trait]
impl server_without_rest::simple_service_server::SimpleService for Svc {
    async fn ping(
        &self,
        request: tonic::Request<server_without_rest::PingRequest>,
    ) -> tonic::Result<tonic::Response<server_without_rest::PingResponse>> {
        Ok(server_without_rest::PingResponse {
            result: format!("{} - pong without rest", request.get_ref().arg),
        }
        .into())
    }
}

#[test]
fn test_switches_leave_out_modules() {
    assert!(FULL.contains("pub mod simple_service_client"));
    assert!(FULL.contains("pub mod simple_service_server"));
    assert!(FULL.contains("pub mod simple_service_tinc"));
    assert!(FULL.contains("transport::Endpoint"));

    assert!(CLIENT_ONLY.contains("pub mod simple_service_client"));
    assert!(!CLIENT_ONLY.contains("pub mod simple_service_server"));
    assert!(!CLIENT_ONLY.contains("pub mod simple_service_tinc"));
    assert!(!CLIENT_ONLY.contains("transport::Endpoint"));

    assert!(!SERVER_ONLY.contains("pub mod simple_service_client"));
    assert!(SERVER_ONLY.contains("pub mod simple_service_server"));
    assert!(SERVER_ONLY.contains("pub mod simple_service_tinc"));
    assert!(SERVER_ONLY.contains("TincService"));

    // The tonic server stays, with the codecs it checks messages with, but
    // nothing that needs tinc's `server` feature.
    assert!(SERVER_WITHOUT_REST.contains("pub mod simple_service_server"));
    assert!(SERVER_WITHOUT_REST.contains("pub mod simple_service_tinc"));
    assert!(SERVER_WITHOUT_REST.contains("PingCodec"));
    assert!(!SERVER_WITHOUT_REST.contains("TincService"));
    assert!(!SERVER_WITHOUT_REST.contains("axum"));
}

/// The client-only and server-only halves are separate Rust types that meet on
/// the wire.
#[tokio::test]
async fn test_client_only_talks_to_server_only() {
    let mut client = client_only::simple_service_client::SimpleServiceClient::new(
        server_only::simple_service_server::SimpleServiceServer::new(Svc {}),
    );

    let response = client
        .ping(client_only::PingRequest {
            arg: "split".into(),
        })
        .await
        .unwrap();

    assert_eq!(response.get_ref().result, "split - pong");

    let mut client = client_only::simple_service_client::SimpleServiceClient::new(
        server_without_rest::simple_service_server::SimpleServiceServer::new(Svc {}),
    );
    let response = client
        .ping(client_only::PingRequest {
            arg: "split".into(),
        })
        .await
        .unwrap();
    assert_eq!(response.get_ref().result, "split - pong without rest");

    let _ = full::PingRequest::default();
}
