//! Covers `Config::compile_protos_with_protox`: `build.rs` compiles two of the
//! test protos again with protox, which must generate the same code as protoc.

mod pb {
    #![allow(clippy::all)]
    include!(concat!(env!("OUT_DIR"), "/protox/simple_service.rs"));
}

#[test]
fn test_protox_matches_protoc() {
    for (protox, protoc) in [
        (
            include_str!(concat!(env!("OUT_DIR"), "/protox/simple_service.rs")),
            include_str!(concat!(env!("OUT_DIR"), "/simple_service.rs")),
        ),
        (
            include_str!(concat!(env!("OUT_DIR"), "/protox/typed_bytes.rs")),
            include_str!(concat!(env!("OUT_DIR"), "/typed_bytes.rs")),
        ),
    ] {
        assert_eq!(protox, protoc);
    }
}

#[test]
fn test_protox_output_compiles() {
    let request = pb::PingRequest {
        arg: "protox".into(),
    };
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        serde_json::json!({ "arg": "protox" })
    );
}
