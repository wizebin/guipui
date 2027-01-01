use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Attribute, Data, DeriveInput, Expr, ExprLit, Fields, Lit, Meta, Result};

use crate::names::snake_case;

fn described(attributes: &[Attribute]) -> String {
    let lines = attributes.iter().filter_map(|attribute| match &attribute.meta {
        Meta::NameValue(named) if named.path.is_ident("doc") => match &named.value {
            Expr::Lit(ExprLit { lit: Lit::Str(words), .. }) => Some(words.value().trim().to_owned()),
            _ => None,
        },
        _ => None,
    });
    lines.collect::<Vec<_>>().join(" ").trim().to_owned()
}

#[derive(Default)]
struct Rules {
    min: Option<Expr>,
    max: Option<Expr>,
    default: Option<Expr>,
    flatten: bool,
}

impl Rules {
    fn parse(attributes: &[Attribute]) -> Result<Rules> {
        let mut rules = Rules::default();
        for attribute in attributes.iter().filter(|attribute| attribute.path().is_ident("typed")) {
            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("flatten") {
                    rules.flatten = true;
                    return Ok(());
                }
                let slot = if meta.path.is_ident("min") {
                    &mut rules.min
                } else if meta.path.is_ident("max") {
                    &mut rules.max
                } else if meta.path.is_ident("default") {
                    &mut rules.default
                } else {
                    return Err(meta.error("expected `min = ..`, `max = ..`, `default = ..` or `flatten`"));
                };
                *slot = Some(meta.value()?.parse()?);
                Ok(())
            })?;
        }
        if let Some(limit) =
            rules.min.as_ref().or(rules.max.as_ref()).or(rules.default.as_ref()).filter(|_| rules.flatten)
        {
            return Err(syn::Error::new(
                limit.span(),
                "`flatten` can't be limited or left out; do that to the fields inside",
            ));
        }
        Ok(rules)
    }

    fn limits(&self) -> TokenStream {
        let limit = |bound: &Option<Expr>| match bound {
            Some(bound) => quote!(::core::option::Option::Some((#bound) as f64)),
            None => quote!(::core::option::Option::None),
        };
        let (min, max) = (limit(&self.min), limit(&self.max));
        quote!(::guipui::command::Limits { min: #min, max: #max })
    }

    fn fallback(&self) -> TokenStream {
        match &self.default {
            Some(words @ Expr::Lit(ExprLit { lit: Lit::Str(_), .. })) => {
                quote!(::core::option::Option::Some(|| ::core::convert::Into::into(#words)))
            }
            Some(default) => quote!(::core::option::Option::Some(|| #default)),
            None => quote!(::core::option::Option::None),
        }
    }
}

pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new(input.generics.span(), "`Typed` needs a type without generics"));
    }
    let [shape, read, write] = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => record(fields.named.iter())?,
            Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                let inner = &fields.unnamed[0].ty;
                [
                    quote!(<#inner as ::guipui::command::Typed>::shape()),
                    quote!(<#inner as ::guipui::command::Typed>::read(value).map(#name)),
                    quote!(::guipui::command::Typed::to_value(&self.0)),
                ]
            }
            _ => return Err(syn::Error::new(name.span(), "`Typed` needs named fields, or a single unnamed one")),
        },
        Data::Enum(data) => {
            let mut names = Vec::new();
            let mut meanings = Vec::new();
            let mut variants = Vec::new();
            for variant in &data.variants {
                if !matches!(variant.fields, Fields::Unit) {
                    return Err(syn::Error::new(variant.span(), "`Typed` needs an enum whose variants hold nothing"));
                }
                names.push(snake_case(&variant.ident.to_string()));
                meanings.push(described(&variant.attrs));
                variants.push(&variant.ident);
            }
            let known = names.join(", ");
            [
                quote!(::guipui::command::Shape::Choice(::std::vec![#((#names.into(), #meanings.into())),*])),
                quote! {
                    let chosen = <::std::string::String as ::guipui::command::Typed>::read(value)?;
                    match chosen.as_str() {
                        #(#names => ::core::result::Result::Ok(#name::#variants),)*
                        _ => ::core::result::Result::Err(::guipui::command::Fault::new(
                            ::std::format!("expected one of {}, got {chosen:?}", #known),
                        )),
                    }
                },
                quote! {
                    ::guipui::command::Value::Text(::std::string::String::from(match self {
                        #(#name::#variants => #names,)*
                    }))
                },
            ]
        }
        Data::Union(_) => return Err(syn::Error::new(name.span(), "`Typed` needs a struct or an enum")),
    };
    Ok(quote! {
        impl ::guipui::command::Typed for #name {
            fn shape() -> ::guipui::command::Shape {
                #shape
            }

            fn read(value: &::guipui::command::Value) -> ::core::result::Result<Self, ::guipui::command::Fault> {
                #read
            }

            fn to_value(&self) -> ::guipui::command::Value {
                #write
            }
        }
    })
}

fn record<'a>(fields: impl Iterator<Item = &'a syn::Field>) -> Result<[TokenStream; 3]> {
    let (mut known, mut shapes, mut reads, mut writes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for field in fields {
        let Some(ident) = &field.ident else { continue };
        let name = ident.to_string().trim_start_matches("r#").to_owned();
        let kind = &field.ty;
        let words = described(&field.attrs);
        let rules = Rules::parse(&field.attrs)?;
        if rules.flatten {
            known.push(quote!(known.extend(
                <#kind as ::guipui::command::Typed>::shape().fields().into_iter().map(|field| field.name)
            );));
            shapes.push(quote!(fields.extend(<#kind as ::guipui::command::Typed>::shape().fields());));
            reads.push(quote!(#ident: value.part::<#kind>()?));
            writes.push(quote!(.and(::guipui::command::Typed::to_value(&self.#ident))));
            continue;
        }
        let (limits, fallback) = (rules.limits(), rules.fallback());
        known.push(quote!(known.push(#name.into());));
        shapes.push(quote!(fields.push(::guipui::command::Field::of::<#kind>(#name, #words, #limits, #fallback));));
        reads.push(quote!(#ident: value.field::<#kind>(#name, #limits, #fallback)?));
        writes.push(quote!(.and(::guipui::command::Value::record([
            (#name, ::guipui::command::Typed::to_value(&self.#ident))
        ]))));
    }
    Ok([
        quote! {
            let mut fields: ::std::vec::Vec<::guipui::command::Field> = ::std::vec::Vec::new();
            #(#shapes)*
            ::guipui::command::Shape::Record(fields)
        },
        quote! {
            let mut known: ::std::vec::Vec<::std::borrow::Cow<'static, str>> = ::std::vec::Vec::new();
            #(#known)*
            value.expect_fields(&known.iter().map(|name| &**name).collect::<::std::vec::Vec<_>>())?;
            ::core::result::Result::Ok(Self { #(#reads),* })
        },
        quote! {
            ::guipui::command::Value::Record(::std::vec::Vec::new())#(#writes)*
        },
    ])
}
