fn main() {
    tinc_build::Config::prost()
        .build_client(false)
        .build_server(false)
        .compile_protos_with_protox(&["pb/slim.proto"], &["pb"])
        .unwrap();
}
