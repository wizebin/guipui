use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::spanned::Spanned;
use syn::{
    Attribute, Expr, FnArg, Generics, Ident, ItemFn, Pat, PatIdent, PatType, Result, Type, WhereClause, parse_quote,
};

use crate::names::pascal_case;

struct Prop {
    attributes: Vec<Attribute>,
    name: Ident,
    pattern: PatIdent,
    kind: Type,
    default: Option<Expr>,
    compared: bool,
}

impl Prop {
    fn parse(argument: &FnArg) -> Result<Prop> {
        let FnArg::Typed(typed) = argument else {
            return Err(syn::Error::new(argument.span(), "components are free functions, not methods"));
        };
        let Pat::Ident(binding @ PatIdent { subpat: None, .. }) = &*typed.pat else {
            return Err(syn::Error::new(typed.pat.span(), "component parameters need plain names; they become props"));
        };
        let mut default = None;
        let mut skip_eq = false;
        let mut attributes = Vec::new();
        for attribute in &typed.attrs {
            if !attribute.path().is_ident("prop") {
                attributes.push(attribute.clone());
                continue;
            }
            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("default") {
                    default = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("skip_eq") {
                    skip_eq = true;
                } else {
                    return Err(meta.error("expected `default = ...` or `skip_eq`"));
                }
                Ok(())
            })?;
        }
        Ok(Prop {
            attributes,
            name: binding.ident.clone(),
            pattern: binding.clone(),
            kind: (*typed.ty).clone(),
            default,
            compared: !skip_eq && binding.ident != "children",
        })
    }
}

fn is_cx(argument: &PatType) -> bool {
    let Type::Reference(reference) = &*argument.ty else {
        return false;
    };
    let Type::Path(path) = &*reference.elem else {
        return false;
    };
    reference.mutability.is_some() && path.path.segments.last().is_some_and(|segment| segment.ident == "Cx")
}

fn mentions(tokens: TokenStream, ident: &Ident) -> bool {
    tokens.into_iter().any(|tree| match tree {
        TokenTree::Ident(found) => found == *ident,
        TokenTree::Group(group) => mentions(group.stream(), ident),
        _ => false,
    })
}

fn bounded<'a>(generics: &Generics, kinds: impl Iterator<Item = &'a Type>, bound: TokenStream) -> Option<WhereClause> {
    let mut generics = generics.clone();
    if !generics.params.is_empty() {
        let clause = generics.make_where_clause();
        clause.predicates.extend(kinds.map(|kind| -> syn::WherePredicate { parse_quote!(#kind: #bound) }));
    }
    generics.where_clause
}

pub fn expand(attribute: TokenStream, item: TokenStream) -> Result<TokenStream> {
    if !attribute.is_empty() {
        return Err(syn::Error::new(attribute.span(), "`#[component]` takes no arguments"));
    }
    let ItemFn { attrs, vis, sig, block } = syn::parse2(item)?;
    if let Some(asyncness) = sig.asyncness {
        return Err(syn::Error::new(asyncness.span(), "components can't be async"));
    }
    let mut arguments = sig.inputs.iter().peekable();
    let cx = match arguments.peek() {
        Some(FnArg::Typed(typed)) if is_cx(typed) => {
            arguments.next();
            let PatType { pat, ty, .. } = typed;
            quote!(#pat: #ty)
        }
        _ => {
            let unused = Ident::new("_cx", Span::mixed_site());
            quote!(#unused: &mut ::guipui::component::Cx)
        }
    };
    let props = arguments.map(Prop::parse).collect::<Result<Vec<_>>>()?;

    let name = &sig.ident;
    let props_name = format_ident!("{}Props", pascal_case(&name.to_string()), span = name.span());
    let render = format_ident!("render_{}", name);
    let generics = &sig.generics;
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    let output = &sig.output;
    let statements = &block.stmts;

    let names = props.iter().map(|prop| &prop.name).collect::<Vec<_>>();
    let fields = props.iter().map(|Prop { attributes, name, kind, .. }| quote!(#(#attributes)* #vis #name: #kind));
    let defaults = props.iter().map(|prop| match &prop.default {
        Some(default) => default.to_token_stream(),
        None => quote!(::core::default::Default::default()),
    });

    let unused = generics
        .type_params()
        .map(|param| &param.ident)
        .filter(|ident| !props.iter().any(|prop| mentions(prop.kind.to_token_stream(), ident)))
        .collect::<Vec<_>>();
    let (phantom_field, phantom_value) = if unused.is_empty() {
        (None, None)
    } else {
        (
            Some(quote!(#vis _phantom: ::core::marker::PhantomData<fn() -> (#(#unused,)*)>,)),
            Some(quote!(_phantom: ::core::marker::PhantomData,)),
        )
    };

    let default_where = bounded(
        generics,
        props.iter().filter(|prop| prop.default.is_none()).map(|prop| &prop.kind),
        quote!(::core::default::Default),
    );
    let clone_where = bounded(generics, props.iter().map(|prop| &prop.kind), quote!(::core::clone::Clone));
    let equal = if props.iter().all(|prop| prop.compared) {
        let compared = if names.is_empty() { quote!(true) } else { quote!(#(self.#names == other.#names)&&*) };
        let equal_where = bounded(generics, props.iter().map(|prop| &prop.kind), quote!(::core::cmp::PartialEq));
        quote! {
            impl #impl_generics ::core::cmp::PartialEq for #props_name #type_generics #equal_where {
                fn eq(&self, other: &Self) -> bool {
                    #compared
                }
            }
        }
    } else {
        // Some props can't be compared, like children, so it renders whenever its parent does.
        quote! {
            impl #impl_generics ::core::cmp::PartialEq for #props_name #type_generics #where_clause {
                fn eq(&self, _other: &Self) -> bool {
                    false
                }
            }
        }
    };
    let patterns = props.iter().map(|prop| &prop.pattern);
    let props_argument = Ident::new("props", Span::mixed_site());
    let turbofish = type_generics.as_turbofish();

    Ok(quote! {
        #vis struct #props_name #generics #where_clause {
            #(#fields,)*
            #phantom_field
        }

        impl #impl_generics ::core::default::Default for #props_name #type_generics #default_where {
            fn default() -> Self {
                Self { #(#names: #defaults,)* #phantom_value }
            }
        }

        impl #impl_generics ::core::clone::Clone for #props_name #type_generics #clone_where {
            fn clone(&self) -> Self {
                Self { #(#names: ::core::clone::Clone::clone(&self.#names),)* #phantom_value }
            }
        }

        #equal

        #(#attrs)*
        #vis fn #name #generics (props: #props_name #type_generics) #output #where_clause {
            ::guipui::component::component(#render #turbofish, props)
        }

        fn #render #generics (#cx, #props_argument: &#props_name #type_generics) #output #where_clause {
            let #props_name { #(#patterns,)* .. } = ::core::clone::Clone::clone(#props_argument);
            #(#statements)*
        }
    })
}
