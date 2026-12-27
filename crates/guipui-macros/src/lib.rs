//! `rsx!` and `#[component]`, which lower to builder calls on `::guipui`, and `#[derive(Typed)]` for what commands take.

mod component;
mod names;
mod typed;
mod view;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

#[proc_macro]
pub fn rsx(input: TokenStream) -> TokenStream {
    view::expand(input.into()).into()
}

#[proc_macro_attribute]
pub fn component(attribute: TokenStream, item: TokenStream) -> TokenStream {
    component::expand(attribute.into(), item.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Lets a struct be what a command takes or answers with. Doc comments describe the fields to whoever calls it, and
/// `#[typed(min = 0, max = 10, default = 5)]` limits one or lets it be left out, as an `Option` can be.
#[proc_macro_derive(Typed, attributes(typed))]
pub fn typed(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    typed::expand(input).unwrap_or_else(syn::Error::into_compile_error).into()
}
