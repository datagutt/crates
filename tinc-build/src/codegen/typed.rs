//! Rewrites the prost output for `bytes` fields annotated with `(tinc.field).typed`.
//!
//! prost-build has no way to give a scalar field a foreign Rust type, and
//! prost-derive only accepts its own field kinds. The one kind whose encoding
//! is delegated to a user type is a oneof: the derive calls `encode`, `merge`
//! and `encoded_len` on the type named in `#[prost(oneof = "...")]`.
//! `tinc::typed::Typed` provides those functions and writes a single
//! length-delimited field, so the field keeps the `bytes` wire format while
//! the struct holds `Option<Typed<T, C, TAG>>`.
//!
//! The rewrite runs on the package file prost-build wrote, before tinc appends
//! its own items.

use std::collections::BTreeSet;

use anyhow::Context;
use proc_macro2::Literal;
use syn::parse_quote;
use syn::punctuated::Punctuated;

use super::prost_sanatize::{to_snake, to_upper_camel};
use crate::types::{
    ProtoMessageType, ProtoModifiedValueType, ProtoPath, ProtoType, ProtoTypeRegistry,
    ProtoTypedBytes, ProtoTypedCodec, ProtoValueType,
};

/// Messages that hold a typed field, directly or through other messages.
///
/// The Rust type of a typed field is arbitrary, so these messages cannot
/// derive `Eq` or `Hash` the way prost-build would for plain bytes.
pub(crate) fn messages_holding_typed(registry: &ProtoTypeRegistry) -> BTreeSet<ProtoPath> {
    let mut holding: BTreeSet<ProtoPath> = registry
        .messages()
        .filter(|message| {
            message.fields.values().any(|field| {
                value_types(&field.ty).any(|ty| matches!(ty, ProtoValueType::Typed(_)))
            })
        })
        .map(|message| message.full_name.clone())
        .collect();

    loop {
        let before = holding.len();
        for message in registry.messages() {
            if !holding.contains(&message.full_name)
                && message
                    .fields
                    .values()
                    .any(|field| refers_to(&field.ty, &holding))
            {
                holding.insert(message.full_name.clone());
            }
        }
        if holding.len() == before {
            return holding;
        }
    }
}

fn value_types(ty: &ProtoType) -> Box<dyn Iterator<Item = &ProtoValueType> + '_> {
    match ty {
        ProtoType::Value(value)
        | ProtoType::Modified(
            ProtoModifiedValueType::Optional(value) | ProtoModifiedValueType::Repeated(value),
        ) => Box::new(std::iter::once(value)),
        ProtoType::Modified(ProtoModifiedValueType::Map(key, value)) => {
            Box::new([key, value].into_iter())
        }
        ProtoType::Modified(ProtoModifiedValueType::OneOf(oneof)) => {
            Box::new(oneof.fields.values().map(|field| &field.ty))
        }
    }
}

fn refers_to(ty: &ProtoType, messages: &BTreeSet<ProtoPath>) -> bool {
    value_types(ty).any(|ty| matches!(ty, ProtoValueType::Message(path) if messages.contains(path)))
}

/// Applies the typed field rewrite to the prost output of one package.
pub(crate) fn rewrite_package(
    file: &mut syn::File,
    package: &str,
    registry: &ProtoTypeRegistry,
    holding_typed: &BTreeSet<ProtoPath>,
) -> anyhow::Result<()> {
    for message in registry.messages().filter(|message| {
        message.package == package
            && holding_typed.contains(&message.full_name)
            && !registry.has_extern(&message.full_name)
    }) {
        rewrite_message(file, message, holding_typed)
            .with_context(|| format!("typed fields of {}", message.full_name))?;
    }

    Ok(())
}

fn rewrite_message(
    file: &mut syn::File,
    message: &ProtoMessageType,
    holding_typed: &BTreeSet<ProtoPath>,
) -> anyhow::Result<()> {
    let relative = message
        .full_name
        .strip_prefix(&*message.package)
        .map(|name| name.trim_start_matches('.'))
        .unwrap_or(&message.full_name);
    let mut segments: Vec<&str> = relative.split('.').collect();
    let name = segments.pop().context("empty message name")?;
    let mut modules: Vec<String> = segments.iter().map(to_snake).collect();

    let items = module_items(&mut file.items, &modules).context("message module not found")?;
    let struct_ident = to_upper_camel(name);
    let item = items
        .iter_mut()
        .find_map(|item| match item {
            syn::Item::Struct(item) if item.ident == struct_ident => Some(item),
            _ => None,
        })
        .with_context(|| format!("struct {struct_ident} not found"))?;

    strip_eq_hash(&mut item.attrs)?;

    for field in message.fields.values() {
        let ProtoType::Modified(ProtoModifiedValueType::Optional(ProtoValueType::Typed(typed))) =
            &field.ty
        else {
            continue;
        };

        let ident = field.rust_ident();
        let rust_field = item
            .fields
            .iter_mut()
            .find(|rust_field| rust_field.ident.as_ref() == Some(&ident))
            .with_context(|| format!("field {ident} not found"))?;
        rewrite_field(rust_field, typed).with_context(|| format!("field {ident}"))?;
    }

    modules.push(to_snake(name));
    for field in message.fields.values() {
        let ProtoType::Modified(ProtoModifiedValueType::OneOf(oneof)) = &field.ty else {
            continue;
        };
        if !refers_to(&field.ty, holding_typed) {
            continue;
        }

        let enum_ident = to_upper_camel(field.full_name.rsplit('.').next().unwrap_or_default());
        let item = module_items(&mut file.items, &modules)
            .and_then(|items| {
                items.iter_mut().find_map(|item| match item {
                    syn::Item::Enum(item) if item.ident == enum_ident => Some(item),
                    _ => None,
                })
            })
            .with_context(|| format!("oneof enum {} not found", oneof.full_name))?;
        strip_eq_hash(&mut item.attrs)?;
    }

    Ok(())
}

fn module_items<'a>(
    mut items: &'a mut Vec<syn::Item>,
    modules: &[String],
) -> Option<&'a mut Vec<syn::Item>> {
    for module in modules {
        items = items.iter_mut().find_map(|item| match item {
            syn::Item::Mod(item) if item.ident == module => {
                item.content.as_mut().map(|(_, items)| items)
            }
            _ => None,
        })?;
    }
    Some(items)
}

/// prost-build derives `Eq` and `Hash` next to `::prost::Message` or `::prost::Oneof`
/// when every field allows it, which plain bytes do.
fn strip_eq_hash(attrs: &mut [syn::Attribute]) -> anyhow::Result<()> {
    for attr in attrs
        .iter_mut()
        .filter(|attr| attr.path().is_ident("derive"))
    {
        let derives = attr
            .parse_args_with(Punctuated::<syn::Path, syn::Token![,]>::parse_terminated)
            .context("derive attribute")?;
        let is_prost = derives.iter().any(|path| {
            path.segments
                .last()
                .is_some_and(|segment| segment.ident == "Message" || segment.ident == "Oneof")
        });
        if !is_prost {
            continue;
        }

        let kept = derives
            .into_iter()
            .filter(|path| !path.is_ident("Eq") && !path.is_ident("Hash"));
        *attr = parse_quote!(#[derive(#(#kept),*)]);
    }

    Ok(())
}

fn rewrite_field(field: &mut syn::Field, typed: &ProtoTypedBytes) -> anyhow::Result<()> {
    let prost_attr = field
        .attrs
        .iter_mut()
        .find(|attr| attr.path().is_ident("prost"))
        .context("prost attribute not found")?;

    let mut tag = None;
    prost_attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("tag") {
            let value: syn::LitStr = meta.value()?.parse()?;
            tag = Some(value.parse_with(|input: syn::parse::ParseStream| {
                input.parse::<syn::LitInt>()?.base10_parse::<u32>()
            })?);
        } else if meta.input.peek(syn::Token![=]) {
            meta.value()?.parse::<syn::Lit>()?;
        }
        Ok(())
    })?;
    let tag = tag.context("prost attribute has no tag")?;

    let rust_type: syn::Type = syn::parse_str(&typed.rust_type).context("rust_type")?;
    let codec: syn::Path = syn::parse_str(codec_path(typed.codec)).expect("valid codec path");
    let tag_literal = Literal::u32_unsuffixed(tag);

    // prost-derive emits `<path>::merge(...)`, so the path needs the turbofish form.
    let oneof_path = format!(
        "::tinc::typed::Typed::<{}, {}, {tag}>",
        typed.rust_type.trim(),
        codec_path(typed.codec),
    );
    let tags = tag.to_string();

    *prost_attr = parse_quote!(#[prost(oneof = #oneof_path, tags = #tags)]);
    field.ty = parse_quote!(
        ::core::option::Option<::tinc::typed::Typed<#rust_type, #codec, #tag_literal>>
    );

    Ok(())
}

fn codec_path(codec: ProtoTypedCodec) -> &'static str {
    match codec {
        ProtoTypedCodec::Json => "::tinc::typed::Json",
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::codegen::cel::CelExpressions;
    use crate::extern_paths::ExternPaths;
    use crate::path_set::PathSet;
    use crate::types::{
        Comments, ProtoFieldOptions, ProtoFieldSerdeOmittable, ProtoMessageField,
        ProtoMessageOptions, ProtoOneOfField, ProtoOneOfOptions, ProtoOneOfType, ProtoVisibility,
    };

    fn options(nullable: bool) -> ProtoFieldOptions {
        ProtoFieldOptions {
            serde_name: String::new(),
            serde_omittable: ProtoFieldSerdeOmittable::False,
            nullable,
            flatten: false,
            visibility: ProtoVisibility::Default,
            cel_exprs: CelExpressions::default(),
            json_schema_ref: None,
        }
    }

    fn field(message: &str, name: &str, ty: ProtoType) -> (String, ProtoMessageField) {
        (
            name.to_owned(),
            ProtoMessageField {
                full_name: ProtoPath::new(format!("{message}.{name}")),
                message: ProtoPath::new(message),
                ty,
                comments: Comments::default(),
                options: options(false),
            },
        )
    }

    fn message(full_name: &str, fields: Vec<(String, ProtoMessageField)>) -> ProtoMessageType {
        ProtoMessageType {
            package: ProtoPath::new("pkg"),
            full_name: ProtoPath::new(full_name),
            comments: Comments::default(),
            options: ProtoMessageOptions::default(),
            fields: fields.into_iter().collect(),
        }
    }

    fn typed(rust_type: &str) -> ProtoType {
        ProtoType::Modified(ProtoModifiedValueType::Optional(ProtoValueType::Typed(
            ProtoTypedBytes {
                rust_type: rust_type.to_owned(),
                codec: ProtoTypedCodec::Json,
            },
        )))
    }

    #[test]
    fn test_rewrite_typed_fields() {
        let mut registry = ProtoTypeRegistry::new(
            crate::Mode::Prost,
            ExternPaths::new(crate::Mode::Prost),
            PathSet::default(),
        );
        registry.register_message(message(
            "pkg.Outer",
            vec![field(
                "pkg.Outer",
                "inner",
                ProtoType::Modified(ProtoModifiedValueType::Optional(ProtoValueType::Message(
                    ProtoPath::new("pkg.Outer.Inner"),
                ))),
            )],
        ));
        registry.register_message(message(
            "pkg.Outer.Inner",
            vec![
                field("pkg.Outer.Inner", "save", typed("::my_crate::Save")),
                field("pkg.Outer.Inner", "type", typed("crate::Kind<u8>")),
                field(
                    "pkg.Outer.Inner",
                    "plain",
                    ProtoType::Value(ProtoValueType::Bytes),
                ),
            ],
        ));
        registry.register_message(message(
            "pkg.Holder",
            vec![field(
                "pkg.Holder",
                "choice",
                ProtoType::Modified(ProtoModifiedValueType::OneOf(ProtoOneOfType {
                    full_name: ProtoPath::new("pkg.Holder.choice"),
                    message: ProtoPath::new("pkg.Holder"),
                    options: ProtoOneOfOptions { tagged: None },
                    fields: IndexMap::from([(
                        "outer".to_owned(),
                        ProtoOneOfField {
                            full_name: ProtoPath::new("pkg.Holder.outer"),
                            message: ProtoPath::new("pkg.Holder"),
                            comments: Comments::default(),
                            ty: ProtoValueType::Message(ProtoPath::new("pkg.Outer")),
                            options: options(false),
                        },
                    )]),
                })),
            )],
        ));
        registry.register_message(message(
            "pkg.Unrelated",
            vec![field(
                "pkg.Unrelated",
                "data",
                ProtoType::Value(ProtoValueType::Bytes),
            )],
        ));

        // Shaped like prost-build's output for the messages above.
        let mut file: syn::File = parse_quote! {
            #[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
            pub struct Outer {
                #[prost(message, optional, tag = "1")]
                pub inner: ::core::option::Option<outer::Inner>,
            }
            pub mod outer {
                #[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
                pub struct Inner {
                    #[prost(bytes = "vec", tag = "1")]
                    #[serde(rename = "save")]
                    pub save: ::prost::alloc::vec::Vec<u8>,
                    #[prost(bytes = "vec", optional, tag = "7")]
                    pub r#type: ::core::option::Option<::prost::alloc::vec::Vec<u8>>,
                    #[prost(bytes = "vec", tag = "3")]
                    pub plain: ::prost::alloc::vec::Vec<u8>,
                }
            }
            #[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
            pub struct Holder {
                #[prost(oneof = "holder::Choice", tags = "1")]
                pub choice: ::core::option::Option<holder::Choice>,
            }
            pub mod holder {
                #[derive(Clone, PartialEq, Eq, Hash, ::prost::Oneof)]
                pub enum Choice {
                    #[prost(message, tag = "1")]
                    Outer(super::Outer),
                }
            }
            #[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
            pub struct Unrelated {
                #[prost(bytes = "vec", tag = "1")]
                pub data: ::prost::alloc::vec::Vec<u8>,
            }
        };

        let holding = messages_holding_typed(&registry);
        rewrite_package(&mut file, "pkg", &registry, &holding).unwrap();

        insta::assert_snapshot!(prettyplease::unparse(&file));
    }

    #[test]
    fn test_messages_holding_typed() {
        let mut registry = ProtoTypeRegistry::new(
            crate::Mode::Prost,
            ExternPaths::new(crate::Mode::Prost),
            PathSet::default(),
        );
        registry.register_message(message(
            "pkg.Leaf",
            vec![field("pkg.Leaf", "save", typed("crate::Save"))],
        ));
        registry.register_message(message(
            "pkg.ByMap",
            vec![field(
                "pkg.ByMap",
                "leaves",
                ProtoType::Modified(ProtoModifiedValueType::Map(
                    ProtoValueType::String,
                    ProtoValueType::Message(ProtoPath::new("pkg.Leaf")),
                )),
            )],
        ));
        registry.register_message(message(
            "pkg.ByList",
            vec![field(
                "pkg.ByList",
                "maps",
                ProtoType::Modified(ProtoModifiedValueType::Repeated(ProtoValueType::Message(
                    ProtoPath::new("pkg.ByMap"),
                ))),
            )],
        ));
        registry.register_message(message(
            "pkg.Plain",
            vec![field(
                "pkg.Plain",
                "data",
                ProtoType::Value(ProtoValueType::Bytes),
            )],
        ));

        let holding = messages_holding_typed(&registry);
        assert_eq!(
            holding.iter().map(|path| path.as_ref()).collect::<Vec<_>>(),
            ["pkg.ByList", "pkg.ByMap", "pkg.Leaf"]
        );
    }
}
