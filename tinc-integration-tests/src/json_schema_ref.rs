//! Covers `(tinc.field).json_schema_ref`.
//!
//! The emitter branch this exercises is one `if let` in
//! `tinc-build/src/codegen/service/openapi.rs`; if it is ever lost in a
//! rebase against upstream tinc, the explicit assertions below fail with a
//! message saying so, and the snapshot changes on top of that.

use tinc::TincService;
use tinc::openapi::OpenApi;

mod pb {
    #![allow(clippy::all)]
    tinc::include_proto!("json_schema_ref");
}

struct Svc {}

#[tonic::async_trait]
impl pb::config_service_server::ConfigService for Svc {
    async fn replace_config(
        &self,
        request: tonic::Request<pb::ReplaceConfigRequest>,
    ) -> tonic::Result<tonic::Response<pb::ConfigDocument>> {
        Ok(pb::ConfigDocument {
            config: request.into_inner().config,
            untyped: None,
        }
        .into())
    }

    async fn patch_config(
        &self,
        request: tonic::Request<pb::ReplaceConfigRequest>,
    ) -> tonic::Result<tonic::Response<pb::ConfigDocument>> {
        Ok(pb::ConfigDocument {
            config: request.into_inner().config,
            untyped: None,
        }
        .into())
    }
}

fn schema() -> serde_json::Value {
    let svc = pb::config_service_tinc::ConfigServiceTinc::new(Svc {});
    serde_json::to_value(svc.openapi_schema()).unwrap()
}

/// The `type` an unannotated `google.protobuf.Value` renders as.
fn free_form_value_type() -> serde_json::Value {
    serde_json::json!(["null", "boolean", "object", "array", "number", "string"])
}

#[test]
fn test_json_schema_ref_annotated_field_is_a_ref() {
    let schema = schema();

    for (direction, component) in [
        ("input", "json_schema_ref.ReplaceConfigRequest"),
        ("output", "json_schema_ref.ConfigDocument"),
    ] {
        let path = format!("/components/schemas/{component}/properties/config/$ref");
        assert_eq!(
            schema.pointer(&path),
            Some(&serde_json::json!("#/components/schemas/EngineConfig")),
            "{direction}: the `json_schema_ref` emitter branch is gone — an annotated \
             `google.protobuf.Value` must render as a $ref, not as a free-form schema",
        );
    }
}

#[test]
fn test_json_schema_ref_unannotated_field_is_unchanged() {
    let schema = schema();

    for (direction, component) in [
        ("input", "json_schema_ref.ReplaceConfigRequest"),
        ("output", "json_schema_ref.ConfigDocument"),
    ] {
        let base = format!("/components/schemas/{component}/properties/untyped");
        assert_eq!(
            schema.pointer(&format!("{base}/type")),
            Some(&free_form_value_type()),
            "{direction}: an unannotated `google.protobuf.Value` must keep the free-form schema",
        );
        assert_eq!(
            schema.pointer(&format!("{base}/$ref")),
            None,
            "{direction}: an unannotated `google.protobuf.Value` must not gain a $ref",
        );
    }
}

#[test]
fn test_json_schema_ref_on_struct_field() {
    let schema = schema();
    let base = "/components/schemas/json_schema_ref.ReplaceConfigRequest/properties";

    assert_eq!(
        schema.pointer(&format!("{base}/overlay/$ref")),
        Some(&serde_json::json!("#/components/schemas/StageOverlay")),
        "an annotated `google.protobuf.Struct` must render as a $ref",
    );
    assert_eq!(
        schema.pointer(&format!("{base}/untyped_struct/type")),
        Some(&serde_json::json!("object")),
        "an unannotated `google.protobuf.Struct` must keep the free-form object schema",
    );
    assert_eq!(
        schema.pointer(&format!("{base}/untyped_struct/$ref")),
        None,
        "an unannotated `google.protobuf.Struct` must not gain a $ref",
    );
}

#[test]
fn test_json_schema_ref_on_extracted_body() {
    let schema = schema();

    // The extracted field is an optional message, so the body schema is
    // `oneOf [null, <the field>]`.
    assert_eq!(
        schema
            .pointer("/paths/~1config/patch/requestBody/content/application~1json/schema/oneOf/1"),
        Some(&serde_json::json!({ "$ref": "#/components/schemas/EngineConfig" })),
        "a `request.json.field` extraction of an annotated field must render as a $ref",
    );
}

/// `json_schema_ref` only names a component; `insert_schema` is what puts one
/// there. Together they make the dangling reference resolvable.
#[test]
fn test_insert_schema_resolves_the_reference() {
    let svc = pb::config_service_tinc::ConfigServiceTinc::new(Svc {});
    let mut openapi: OpenApi = svc.openapi_schema();

    openapi
        .insert_schema(
            "EngineConfig",
            serde_json::json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "EngineConfig",
                "type": "object",
                "properties": { "scenes": { "$ref": "#/$defs/Scene" } },
                "$defs": { "Scene": { "type": "object" } }
            }),
        )
        .unwrap();

    let value = serde_json::to_value(&openapi).unwrap();
    assert_eq!(
        value.pointer("/components/schemas/EngineConfig/properties/scenes/$ref"),
        Some(&serde_json::json!("#/components/schemas/Scene")),
    );
    assert!(
        value
            .pointer("/components/schemas/Scene")
            .is_some_and(|s| s.is_object())
    );
}

#[test]
fn test_json_schema_ref_rest_schema() {
    let svc = pb::config_service_tinc::ConfigServiceTinc::new(Svc {});
    insta::assert_json_snapshot!(svc.openapi_schema());
}
