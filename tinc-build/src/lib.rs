//! The code generator for [`tinc`](https://crates.io/crates/tinc).
#![cfg_attr(feature = "docs", doc = "## Feature flags")]
#![cfg_attr(feature = "docs", doc = document_features::document_features!())]
//! ## Usage
//!
//! In your `build.rs`:
//!
//! ```rust,no_run
//! # #[allow(clippy::needless_doctest_main)]
//! fn main() {
//!     tinc_build::Config::prost()
//!         .compile_protos(&["proto/test.proto"], &["proto"])
//!         .unwrap();
//! }
//! ```
//!
//! Look at [`Config`] to see different options to configure the generator.
//!
//! ## Without protoc
//!
//! `Config::compile_protos` runs `protoc`. With the `protox` feature,
//! `Config::compile_protos_with_protox` compiles the same protos in Rust with
//! [`protox`](https://crates.io/crates/protox), so the build needs no `protoc`
//! installed:
//!
//! ```rust,no_run
//! # #[allow(clippy::needless_doctest_main)]
//! # #[cfg(feature = "protox")]
//! fn main() {
//!     tinc_build::Config::prost()
//!         .compile_protos_with_protox(&["proto/test.proto"], &["proto"])
//!         .unwrap();
//! }
//! # #[cfg(not(feature = "protox"))]
//! # fn main() {}
//! ```
//!
//! A `FileDescriptorSet` compiled some other way (`buf build`, a checked in
//! descriptor set) goes to `Config::load_fds` as encoded bytes. It must
//! contain `tinc/annotations.proto` and source info if the generated code
//! should carry the proto comments.
//!
//! ## License
//!
//! This project is licensed under the MIT or Apache-2.0 license.
//! You can choose between one of them if you use this work.
//!
//! `SPDX-License-Identifier: MIT OR Apache-2.0`
#![cfg_attr(all(coverage_nightly, test), feature(coverage_attribute))]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![deny(missing_docs)]
#![deny(unsafe_code)]
#![deny(unreachable_pub)]
#![deny(clippy::mod_module_files)]
#![cfg_attr(not(feature = "prost"), allow(unused_variables, dead_code))]

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Context;
use extern_paths::ExternPaths;

use crate::path_set::PathSet;

mod codegen;
mod extern_paths;
mod path_set;

#[cfg(feature = "prost")]
mod prost_explore;

mod types;

/// The mode to use for the generator, currently we only support `prost` codegen.
#[derive(Debug, Clone, Copy)]
pub enum Mode {
    /// Use `prost` to generate the protobuf structures
    #[cfg(feature = "prost")]
    Prost,
}

impl quote::ToTokens for Mode {
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        match self {
            #[cfg(feature = "prost")]
            Mode::Prost => quote::quote!(prost).to_tokens(tokens),
            #[cfg(not(feature = "prost"))]
            _ => unreachable!(),
        }
    }
}

#[derive(Default, Debug)]
struct PathConfigs {
    btree_maps: Vec<String>,
    bytes: Vec<String>,
    boxed: Vec<String>,
    floats_with_non_finite_vals: PathSet,
}

/// A config for configuring how tinc builds / generates code.
#[derive(Debug)]
pub struct Config {
    disable_tinc_include: bool,
    root_module: bool,
    build_client: bool,
    build_server: bool,
    build_rest: bool,
    build_transport: bool,
    mode: Mode,
    paths: PathConfigs,
    extern_paths: ExternPaths,
    out_dir: PathBuf,
}

impl Config {
    /// New config with prost mode.
    #[cfg(feature = "prost")]
    pub fn prost() -> Self {
        Self::new(Mode::Prost)
    }

    /// Make a new config with a given mode.
    pub fn new(mode: Mode) -> Self {
        Self::new_with_out_dir(mode, std::env::var_os("OUT_DIR").expect("OUT_DIR not set"))
    }

    /// Make a new config with a given mode.
    pub fn new_with_out_dir(mode: Mode, out_dir: impl Into<PathBuf>) -> Self {
        Self {
            disable_tinc_include: false,
            mode,
            paths: PathConfigs::default(),
            extern_paths: ExternPaths::new(mode),
            root_module: true,
            build_client: true,
            build_server: true,
            build_rest: true,
            build_transport: true,
            out_dir: out_dir.into(),
        }
    }

    /// Generate the tonic client of each service (`<service>_client`). On by default.
    pub fn build_client(&mut self, enable: bool) -> &mut Self {
        self.build_client = enable;
        self
    }

    /// Generate the tonic server of each service (`<service>_server`) and the tinc
    /// REST service built on it (`<service>_tinc`). On by default.
    pub fn build_server(&mut self, enable: bool) -> &mut Self {
        self.build_server = enable;
        self
    }

    /// Generate the tinc REST service of each server (`<Service>Tinc` and its
    /// axum routes). On by default. Turn it off for a crate that serves gRPC
    /// alone, or calls a service's trait in process, which then builds without
    /// tinc's `server` feature. The `<service>_tinc` module stays, with the
    /// codecs the tonic server checks messages with. Has no effect while
    /// `build_server` is off, which leaves out both.
    pub fn build_rest(&mut self, enable: bool) -> &mut Self {
        self.build_rest = enable;
        self
    }

    /// Generate the parts of the clients that need `tonic::transport`, such as
    /// `connect`. Turn it off for targets without it, like `wasm32-unknown-unknown`,
    /// where the client runs over another `GrpcService`. On by default, and only
    /// has an effect with the `transport` feature of this crate (or of
    /// `tonic-build`), which generates that code in the first place.
    pub fn build_transport(&mut self, enable: bool) -> &mut Self {
        self.build_transport = enable;
        self
    }

    /// Use the Rust types another crate generated for a proto package, instead
    /// of generating them again. `proto_path` names the package (or a message
    /// in it), such as `.engine.cluster.v1`, and `rust_path` the module that
    /// holds its types, such as `::engine_cluster::pb`.
    ///
    /// The protos must still import the package's files, so their descriptors
    /// reach the generator, but no code is written for it. The other crate must
    /// generate the package with tinc too, since the messages here call tinc's
    /// traits on the types there. Off by default: every imported package is
    /// generated here.
    pub fn extern_path(
        &mut self,
        proto_path: impl std::fmt::Display,
        rust_path: &str,
    ) -> anyhow::Result<&mut Self> {
        let rust_path: syn::Path =
            syn::parse_str(rust_path).with_context(|| format!("{rust_path} is no Rust path"))?;
        let proto_path = proto_path.to_string();
        self.extern_paths
            .insert(proto_path.trim_start_matches('.'), rust_path);
        Ok(self)
    }

    /// Disable tinc auto-include. By default tinc will add its own
    /// annotations into the include path of protoc.
    pub fn disable_tinc_include(&mut self) -> &mut Self {
        self.disable_tinc_include = true;
        self
    }

    /// Disable the root module generation
    /// which allows for `tinc::include_protos!()` without
    /// providing a package.
    pub fn disable_root_module(&mut self) -> &mut Self {
        self.root_module = false;
        self
    }

    /// Specify a path to generate a `BTreeMap` instead of a `HashMap` for proto map.
    pub fn btree_map(&mut self, path: impl std::fmt::Display) -> &mut Self {
        self.paths.btree_maps.push(path.to_string());
        self
    }

    /// Specify a path to generate `bytes::Bytes` instead of `Vec<u8>` for proto bytes.
    pub fn bytes(&mut self, path: impl std::fmt::Display) -> &mut Self {
        self.paths.bytes.push(path.to_string());
        self
    }

    /// Specify a path to wrap around a `Box` instead of including it directly into the struct.
    pub fn boxed(&mut self, path: impl std::fmt::Display) -> &mut Self {
        self.paths.boxed.push(path.to_string());
        self
    }

    /// Specify a path to float/double field (or derivative, like repeated float/double)
    /// that must use serializer/deserializer with non-finite values support (NaN/Infinity).
    pub fn float_with_non_finite_vals(&mut self, path: impl std::fmt::Display) -> &mut Self {
        self.paths.floats_with_non_finite_vals.insert(path);
        self
    }

    /// Compile and generate all the protos with the includes.
    pub fn compile_protos(
        &mut self,
        protos: &[impl AsRef<Path>],
        includes: &[impl AsRef<Path>],
    ) -> anyhow::Result<()> {
        match self.mode {
            #[cfg(feature = "prost")]
            Mode::Prost => self.compile_protos_prost(protos, includes),
        }
    }

    /// Compile and generate all the protos with the includes, using
    /// [`protox`](https://crates.io/crates/protox) instead of `protoc`.
    #[cfg(feature = "protox")]
    pub fn compile_protos_with_protox(
        &mut self,
        protos: &[impl AsRef<Path>],
        includes: &[impl AsRef<Path>],
    ) -> anyhow::Result<()> {
        let mut includes = includes.iter().map(|i| i.as_ref()).collect::<Vec<_>>();
        let tinc_include = self.write_tinc_annotations()?;
        includes.push(&tinc_include);

        let mut compiler = protox::Compiler::new(includes).context("failed to load includes")?;
        compiler.include_imports(true).include_source_info(true);
        compiler
            .open_files(protos)
            .context("failed to compile protos")?;
        // Encoded by protox rather than through `prost_types`, which would drop
        // the tinc options: they are extensions.
        self.load_fds(compiler.encode_file_descriptor_set().as_slice())
    }

    /// Generate tinc code based on a precompiled FileDescriptorSet.
    pub fn load_fds(&mut self, fds: impl bytes::Buf) -> anyhow::Result<()> {
        match self.mode {
            #[cfg(feature = "prost")]
            Mode::Prost => self.load_fds_prost(fds),
        }
    }

    /// Writes `tinc/annotations.proto` into the out dir and returns the include
    /// path that holds it.
    fn write_tinc_annotations(&self) -> anyhow::Result<PathBuf> {
        let tinc_out = self.out_dir.join("tinc");
        std::fs::create_dir_all(&tinc_out).context("failed to create tinc directory")?;
        std::fs::write(
            tinc_out.join("annotations.proto"),
            tinc_pb_prost::TINC_ANNOTATIONS,
        )
        .context("failed to write tinc_annotations.rs")?;
        Ok(self.out_dir.clone())
    }

    #[cfg(feature = "prost")]
    fn compile_protos_prost(
        &mut self,
        protos: &[impl AsRef<Path>],
        includes: &[impl AsRef<Path>],
    ) -> anyhow::Result<()> {
        let fd_path = self.out_dir.join("tinc.fd.bin");

        let mut config = prost_build::Config::new();
        config.file_descriptor_set_path(&fd_path);

        let mut includes = includes.iter().map(|i| i.as_ref()).collect::<Vec<_>>();
        let tinc_include = self.write_tinc_annotations()?;
        includes.push(&tinc_include);

        config
            .load_fds(protos, &includes)
            .context("failed to generate tonic fds")?;
        let fds_bytes = std::fs::read(fd_path).context("failed to read tonic fds")?;
        self.load_fds_prost(fds_bytes.as_slice())
    }

    #[cfg(feature = "prost")]
    fn load_fds_prost(&mut self, fds: impl bytes::Buf) -> anyhow::Result<()> {
        use std::collections::BTreeMap;

        use codegen::prost_sanatize::to_snake;
        use codegen::utils::get_common_import_path;
        use proc_macro2::Span;
        use prost::Message;
        use prost_reflect::DescriptorPool;
        use prost_types::FileDescriptorSet;
        use quote::{ToTokens, quote};
        use syn::parse_quote;
        use types::{ProtoPath, ProtoTypeRegistry};

        let pool = DescriptorPool::decode(fds).context("failed to add tonic fds")?;

        let mut registry = ProtoTypeRegistry::new(
            self.mode,
            self.extern_paths.clone(),
            self.paths.floats_with_non_finite_vals.clone(),
        );

        let mut config = prost_build::Config::new();
        config.out_dir(&self.out_dir);

        // This option is provided to make sure prost_build does not internally
        // set extern_paths. We manage that via a re-export of prost_types in the
        // tinc crate.
        config.compile_well_known_types();

        config.btree_map(self.paths.btree_maps.iter());
        self.paths.boxed.iter().for_each(|path| {
            config.boxed(path);
        });
        config.bytes(self.paths.bytes.iter());

        for (proto, rust) in self.extern_paths.paths() {
            let proto = if proto.starts_with('.') {
                proto.to_string()
            } else {
                format!(".{proto}")
            };
            // prost reads the path as text and takes `crate ::` with its space for a
            // segment named `crate`, which it escapes.
            let rust = rust.to_token_stream().to_string().replace(' ', "");
            config.extern_path(proto, rust);
        }

        prost_explore::Extensions::new(&pool)
            .process(&mut registry)
            .context("failed to process extensions")?;

        for path in registry.boxed_fields() {
            config.boxed(format!(".{}", &**path));
        }

        let mut packages =
            codegen::generate_modules(&registry, self.build_server, self.build_rest)?;

        packages.iter_mut().for_each(|(path, package)| {
            if self.extern_paths.contains(path) {
                return;
            }

            package.enum_configs().for_each(|(path, enum_config)| {
                if self.extern_paths.contains(path) {
                    return;
                }

                enum_config.attributes().for_each(|attribute| {
                    config.enum_attribute(path, attribute.to_token_stream().to_string());
                });
                enum_config.variants().for_each(|variant| {
                    let path = format!("{path}.{variant}");
                    enum_config
                        .variant_attributes(variant)
                        .for_each(|attribute| {
                            config.field_attribute(&path, attribute.to_token_stream().to_string());
                        });
                });
            });

            package
                .message_configs()
                .for_each(|(path, message_config)| {
                    if self.extern_paths.contains(path) {
                        return;
                    }

                    message_config.attributes().for_each(|attribute| {
                        config.message_attribute(path, attribute.to_token_stream().to_string());
                    });
                    message_config.fields().for_each(|field| {
                        let path = format!("{path}.{field}");
                        message_config
                            .field_attributes(field)
                            .for_each(|attribute| {
                                config.field_attribute(
                                    &path,
                                    attribute.to_token_stream().to_string(),
                                );
                            });
                    });
                    message_config
                        .oneof_configs()
                        .for_each(|(field, oneof_config)| {
                            let path = format!("{path}.{field}");
                            oneof_config.attributes().for_each(|attribute| {
                                // In prost oneofs (container) are treated as enums
                                config
                                    .enum_attribute(&path, attribute.to_token_stream().to_string());
                            });
                            oneof_config.fields().for_each(|field| {
                                let path = format!("{path}.{field}");
                                oneof_config.field_attributes(field).for_each(|attribute| {
                                    config.field_attribute(
                                        &path,
                                        attribute.to_token_stream().to_string(),
                                    );
                                });
                            });
                        });
                });

            package
                .extra_items
                .extend(package.services.iter().flat_map(|service| {
                    let mut builder = tonic_build::CodeGenBuilder::new();

                    builder
                        .emit_package(true)
                        .build_transport(self.build_transport);

                    let make_service = |is_client: bool| {
                        let mut builder = tonic_build::manual::Service::builder()
                            .name(service.name())
                            .package(&service.package);

                        if !service.comments.is_empty() {
                            builder = builder.comment(service.comments.to_string());
                        }

                        service
                        .methods
                        .iter()
                        .fold(builder, |service_builder, (name, method)| {
                            let codec_path = if let Some(Some(codec_path)) =
                                (!is_client).then_some(method.codec_path.as_ref())
                            {
                                let path = get_common_import_path(&service.full_name, codec_path);
                                quote!(#path::<::tinc::reexports::tonic_prost::ProstCodec<_, _>>)
                            } else {
                                quote!(::tinc::reexports::tonic_prost::ProstCodec)
                            };

                            let mut builder = tonic_build::manual::Method::builder()
                                .input_type(
                                    registry
                                        .resolve_rust_path(
                                            &service.full_name,
                                            method.input.value_type().proto_path(),
                                        )
                                        .unwrap()
                                        .to_token_stream()
                                        .to_string(),
                                )
                                .output_type(
                                    registry
                                        .resolve_rust_path(
                                            &service.full_name,
                                            method.output.value_type().proto_path(),
                                        )
                                        .unwrap()
                                        .to_token_stream()
                                        .to_string(),
                                )
                                .codec_path(codec_path.to_string())
                                .name(to_snake(name))
                                .route_name(name);

                            if method.input.is_stream() {
                                builder = builder.client_streaming()
                            }

                            if method.output.is_stream() {
                                builder = builder.server_streaming();
                            }

                            if !method.comments.is_empty() {
                                builder = builder.comment(method.comments.to_string());
                            }

                            service_builder.method(builder.build())
                        })
                        .build()
                    };

                    let generate = |tokens: proc_macro2::TokenStream| -> syn::Item {
                        let mut module: syn::ItemMod = syn::parse2(tokens).unwrap();
                        module.content.as_mut().unwrap().1.insert(
                            0,
                            parse_quote!(
                                use ::tinc::reexports::tonic;
                            ),
                        );
                        module.into()
                    };

                    let client = self
                        .build_client
                        .then(|| generate(builder.generate_client(&make_service(true), "")));
                    let server = self
                        .build_server
                        .then(|| generate(builder.generate_server(&make_service(false), "")));

                    client.into_iter().chain(server)
                }));
        });

        for package in packages.keys() {
            match std::fs::remove_file(self.out_dir.join(format!("{package}.rs"))) {
                Err(err) if err.kind() != ErrorKind::NotFound => {
                    return Err(anyhow::anyhow!(err).context("remove"));
                }
                _ => {}
            }
        }

        let fds = FileDescriptorSet {
            file: pool.file_descriptor_protos().cloned().collect(),
        };

        let fd_path = self.out_dir.join("tinc.fd.bin");
        std::fs::write(fd_path, fds.encode_to_vec()).context("write fds")?;

        config.compile_fds(fds).context("prost compile")?;

        let holding_typed = codegen::typed::messages_holding_typed(&registry);
        for (package, module) in &mut packages {
            if self.extern_paths.contains(package) {
                continue;
            };

            let path = self.out_dir.join(format!("{package}.rs"));
            write_module(&path, std::mem::take(&mut module.extra_items), |file| {
                codegen::typed::rewrite_package(file, package, &registry, &holding_typed)
            })
            .with_context(|| package.to_owned())?;
        }

        #[derive(Default)]
        struct Module<'a> {
            proto_path: Option<&'a ProtoPath>,
            children: BTreeMap<&'a str, Module<'a>>,
        }

        impl ToTokens for Module<'_> {
            fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
                let include = self
                    .proto_path
                    .map(|p| p.as_ref())
                    .map(|path| quote!(include!(concat!(#path, ".rs"));));
                let children = self.children.iter().map(|(part, child)| {
                    let ident = syn::Ident::new(&to_snake(part), Span::call_site());
                    quote! {
                        #[allow(clippy::all)]
                        pub mod #ident {
                            #child
                        }
                    }
                });
                quote! {
                    #include
                    #(#children)*
                }
                .to_tokens(tokens);
            }
        }

        if self.root_module {
            let mut module = Module::default();
            for package in packages.keys() {
                if self.extern_paths.contains(package) {
                    continue;
                }
                let mut module = &mut module;
                for part in package.split('.') {
                    module = module.children.entry(part).or_default();
                }
                module.proto_path = Some(package);
            }

            let file: syn::File = parse_quote!(#module);
            std::fs::write(
                self.out_dir.join("___root_module.rs"),
                prettyplease::unparse(&file),
            )
            .context("write root module")?;
        }

        Ok(())
    }
}

fn write_module(
    path: &std::path::Path,
    module: Vec<syn::Item>,
    rewrite: impl FnOnce(&mut syn::File) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let mut file = match std::fs::read_to_string(path) {
        Ok(content) if !content.is_empty() => syn::parse_file(&content).context("parse")?,
        Err(err) if err.kind() != ErrorKind::NotFound => {
            return Err(anyhow::anyhow!(err).context("read"));
        }
        _ => syn::File {
            attrs: Vec::new(),
            items: Vec::new(),
            shebang: None,
        },
    };

    rewrite(&mut file)?;
    file.items.extend(module);
    std::fs::write(path, prettyplease::unparse(&file)).context("write")?;

    Ok(())
}
