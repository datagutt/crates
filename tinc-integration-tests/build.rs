#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
#![cfg_attr(coverage_nightly, coverage(off))]

fn main() {
    let mut config = tinc_build::Config::prost();
    config
        .btree_map(".")
        .float_with_non_finite_vals(".floats.FloatMessageWithNonFinite")
        .float_with_non_finite_vals(
            ".floats.FloatMessageWithSomeNonFinite.f32_with_non_finite_serializer",
        )
        .float_with_non_finite_vals(
            ".floats.FloatMessageWithSomeNonFinite.f64_with_non_finite_serializer",
        )
        .float_with_non_finite_vals(".expressions.FloatExpressions")
        .float_with_non_finite_vals(".expressions.DoubleExpressions");

    if let Some(pre_compiled_fds) = std::env::var_os("TINC_INTEGRATION_COMPILED_FD") {
        let fds = std::fs::read(pre_compiled_fds).expect("pre_compiled_fds not found");
        config.load_fds(fds.as_slice()).unwrap();
    } else {
        config
            .compile_protos(
                &[
                    "pb/simple.proto",
                    "pb/recursive.proto",
                    "pb/simple_enum.proto",
                    "pb/nested.proto",
                    "pb/flattened.proto",
                    "pb/oneof.proto",
                    "pb/renamed.proto",
                    "pb/visibility.proto",
                    "pb/well_known.proto",
                    "pb/simple_service.proto",
                    "pb/bytes_service.proto",
                    "pb/expressions.proto",
                    "pb/floats.proto",
                    "pb/bool_expressions.proto",
                    "pb/sfixed_sint.proto",
                    "pb/advanced_service.proto",
                    "pb/message_cel.proto",
                    "pb/optional_fields.proto",
                    "pb/streaming_service.proto",
                    "pb/json_schema_ref.proto",
                    "pb/typed_bytes.proto",
                    "pb/boxed.proto",
                    "pb/extern_part.proto",
                ],
                &["pb"],
            )
            .unwrap();
    }

    // `src/protox.rs` compares this with the protoc output above.
    let protox_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("protox");
    std::fs::create_dir_all(&protox_dir).unwrap();
    tinc_build::Config::new_with_out_dir(tinc_build::Mode::Prost, protox_dir)
        .btree_map(".")
        .compile_protos_with_protox(
            &["pb/simple_service.proto", "pb/typed_bytes.proto"],
            &["pb"],
        )
        .unwrap();

    // The same descriptors again with only one side of each service, and a
    // server without its REST routes, for `src/codegen_switches.rs`.
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let fds = std::fs::read(out_dir.join("tinc.fd.bin")).unwrap();
    for (dir, client, server, rest) in [
        ("client_only", true, false, true),
        ("server_only", false, true, true),
        ("server_without_rest", false, true, false),
    ] {
        let dir = out_dir.join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        tinc_build::Config::new_with_out_dir(tinc_build::Mode::Prost, dir)
            .build_client(client)
            .build_server(server)
            .build_rest(rest)
            .build_transport(false)
            .load_fds(fds.as_slice())
            .unwrap();
    }

    // `extern_user` with the types of `extern_part` from the module above, for
    // `src/extern_path.rs`.
    let extern_dir = out_dir.join("extern_user");
    std::fs::create_dir_all(&extern_dir).unwrap();
    tinc_build::Config::new_with_out_dir(tinc_build::Mode::Prost, extern_dir)
        .btree_map(".")
        .extern_path(".extern_part", "crate::extern_path::part")
        .unwrap()
        .compile_protos_with_protox(&["pb/extern_user.proto"], &["pb"])
        .unwrap();
}
