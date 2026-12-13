use prost::Message;
use prost_types::FileDescriptorSet;

fn main() {
    println!("cargo:rerun-if-changed=./annotations.proto");

    let descriptor_out =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("tinc.annotations.pb");

    // protox compiles the annotations in Rust, so building tinc never needs protoc installed.
    let fds = match std::env::var("TINC_COMPILED_FD") {
        Ok(pre_compiled_fd) => {
            FileDescriptorSet::decode(std::fs::read(pre_compiled_fd).unwrap().as_slice()).unwrap()
        }
        Err(_) => protox::compile(["annotations.proto"], ["."])
            .unwrap_or_else(|e| panic!("Failed to compile annotations.proto: {e}")),
    };

    std::fs::write(&descriptor_out, fds.encode_to_vec()).unwrap();
    prost_build::Config::new()
        .compile_fds(fds)
        .unwrap_or_else(|e| panic!("Failed to compile annotations.proto: {e}"));
}
