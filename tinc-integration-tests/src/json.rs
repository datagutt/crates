//! Covers `tinc::json`, which reads message JSON without a server.

use std::collections::BTreeMap;

use tinc::json::{Error, Violation};

mod simple {
    #![allow(clippy::all)]
    tinc::include_proto!("simple");
}

mod optional_fields {
    #![allow(clippy::all)]
    tinc::include_proto!("optional_fields");
}

fn violations(error: Error) -> Vec<(String, String)> {
    match error {
        Error::Invalid(violations) => violations
            .into_iter()
            .map(|Violation { field, description }| (field, description))
            .collect(),
        other => panic!("expected field violations, got {other:?}"),
    }
}

#[test]
fn test_json_from_str_reads_a_message() {
    let message: simple::SimpleMessage =
        tinc::json::from_str(r#"{"name": "test", "values": ["a", "b"], "key_values": {"k": "v"}}"#)
            .unwrap();

    assert_eq!(
        message,
        simple::SimpleMessage {
            name: "test".to_owned(),
            values: vec!["a".to_owned(), "b".to_owned()],
            key_values: BTreeMap::from([("k".to_owned(), "v".to_owned())]),
        }
    );
}

#[test]
fn test_json_collects_every_field_error() {
    let error = tinc::json::from_slice::<simple::SimpleMessage>(
        br#"{"values": [1], "key_values": {}, "extra": true}"#,
    )
    .unwrap_err();

    insta::assert_debug_snapshot!(violations(error), @r#"
    [
        (
            "values[0]",
            "invalid type: integer `1`, expected a string at line 1 column 13",
        ),
        (
            "extra",
            "unknown field",
        ),
        (
            "name",
            "missing field",
        ),
    ]
    "#);
}

#[test]
fn test_json_checks_constraints() {
    let error = tinc::json::from_str::<optional_fields::OptionalPrimitives>(
        r#"{"opt_string": "", "opt_int32": -1}"#,
    )
    .unwrap_err();

    insta::assert_debug_snapshot!(violations(error), @r#"
    [
        (
            "opt_string",
            "value must be at least `1` characters long",
        ),
        (
            "opt_int32",
            "value must be greater than or equal to `0`",
        ),
    ]
    "#);
}

#[test]
fn test_json_rejects_malformed_input() {
    for input in [
        "",
        "{\"name\": ",
        r#"{"name": "a", "values": [], "key_values": {}} []"#,
    ] {
        let error = tinc::json::from_str::<simple::SimpleMessage>(input).unwrap_err();
        assert!(matches!(error, Error::Json(_)), "{input:?} gave {error:?}");
    }
}
