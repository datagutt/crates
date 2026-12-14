#![cfg(test)]
#![cfg_attr(all(coverage_nightly, test), feature(coverage_attribute))]
#![cfg_attr(coverage_nightly, coverage(off))]

mod advanced_service;
mod bool_expressions;
mod boxed;
mod bytes_service;
mod codegen_switches;
mod expressions;
mod extern_path;
mod flattened;
mod floats;
mod json;
mod json_schema_ref;
mod message_cel;
mod nested;
mod oneof;
mod optional_fields;
mod protox;
mod recursive;
mod renamed;
mod sfixed_sint;
mod simple;
mod simple_enum;
mod simple_service;
mod streaming_service;
mod typed_bytes;
mod visibility;
mod well_known;
