use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use rstml::node::{KVAttributeValue, KeyedAttributeValue, Node, NodeAttribute, NodeBlock, NodeElement, NodeName};
use rstml::{Infallible, Parser, ParserConfig};
use syn::spanned::Spanned;
use syn::{Block, Expr, ExprBlock, ExprLit, ExprPath, Ident, Lit, LitStr, Result, Stmt, parse_quote_spanned};

use crate::names::{pascal_case, snake_case};

const CONTAINERS: &[&str] = &["column", "row", "wrap", "stack", "scroll", "hscroll", "spacer"];
const WITH_ARGUMENTS: &[(&str, &[&str])] = &[
    ("list", &["count", "extent", "row"]),
    ("svg", &["src"]),
    ("image", &["id", "size"]),
    ("asset", &["path", "size"]),
    ("tiled", &["path", "tile"]),
    ("tiles", &["min"]),
    ("grid", &["rows", "columns", "cell"]),
    ("input", &["value"]),
    ("picture", &["of"]),
    ("panel", &["of"]),
    ("native", &["name", "given"]),
    ("canvas", &["canvas"]),
    ("painted", &["deps", "paint"]),
];

pub fn expand(input: TokenStream) -> TokenStream {
    let config = ParserConfig::new().number_of_top_level_nodes(1);
    let (nodes, diagnostics) = Parser::new(config).parse_recoverable(input).split_vec();
    let lowered = match diagnostics.into_iter().map(syn::Error::from).reduce(combine) {
        Some(error) => Err(error),
        None => root(&nodes),
    };
    lowered.unwrap_or_else(|error| {
        let errors = error.into_compile_error();
        // Diverges, so the errors above are the only ones reported.
        quote!({ #errors ::core::unreachable!() })
    })
}

fn combine(mut first: syn::Error, second: syn::Error) -> syn::Error {
    first.combine(second);
    first
}

fn root(nodes: &[Node]) -> Result<TokenStream> {
    match nodes {
        [Node::Element(element)] => lower_element(element),
        [Node::Fragment(fragment)] => Ok(collect(&children(&fragment.children)?)),
        [node] => Err(syn::Error::new(node.span(), "expected an element or a `<>...</>` fragment")),
        _ => Err(syn::Error::new(Span::call_site(), "expected one element")),
    }
}

enum Child {
    Element(TokenStream),
    Value(TokenStream),
    Text(LitStr),
}

impl ToTokens for Child {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        match self {
            Child::Element(lowered) | Child::Value(lowered) => lowered.to_tokens(tokens),
            Child::Text(literal) => literal.to_tokens(tokens),
        }
    }
}

fn children(nodes: &[Node]) -> Result<Vec<Child>> {
    let mut lowered = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            Node::Element(element) => lowered.push(Child::Element(lower_element(element)?)),
            Node::Block(block) => lowered.push(Child::Value(block_value(block).into_token_stream())),
            Node::Text(text) => lowered.push(Child::Text(text.value.clone())),
            Node::Comment(_) => {}
            Node::RawText(raw) if raw.is_empty() => {}
            Node::RawText(raw) => return Err(syn::Error::new(raw.span(), "text needs quotes: \"like this\"")),
            Node::Fragment(fragment) => lowered.extend(children(&fragment.children)?),
            Node::Doctype(doctype) => return Err(syn::Error::new(doctype.span(), "doctypes aren't supported")),
            Node::Custom(_) => unreachable!("no custom nodes are configured"),
        }
    }
    Ok(lowered)
}

fn collect(children: &[Child]) -> TokenStream {
    if children.iter().all(|child| matches!(child, Child::Element(_))) {
        return quote!(::std::vec![#(#children),*]);
    }
    let list = Ident::new("children", Span::mixed_site());
    quote!({
        let mut #list = ::std::vec::Vec::new();
        #(::guipui::element::IntoChildren::add_to(#children, &mut #list);)*
        #list
    })
}

fn unbraced(block: &Block) -> Expr {
    match block.stmts.as_slice() {
        [Stmt::Expr(expr, None)] => expr.clone(),
        _ => Expr::Block(ExprBlock { attrs: Vec::new(), label: None, block: block.clone() }),
    }
}

fn block_value(block: &NodeBlock) -> Expr {
    match block {
        NodeBlock::ValidBlock(block) => unbraced(block),
        NodeBlock::Invalid(invalid) => Expr::Verbatim(invalid.to_token_stream()),
    }
}

/// Builder methods with no argument, where a name alone would otherwise pass `true`.
const WITH_NOTHING: &[&str] = &[
    "absolute",
    "autofocus",
    "center_content",
    "center_self",
    "clip",
    "cull",
    "decorative",
    "fill",
    "focus_scope",
    "horizontal",
    "multiline",
    "needs_confirmation",
    "password",
    "private",
    "selectable",
    "selection_group",
    "truncate",
    "truncate_middle",
    "vertical",
];

struct Attribute {
    name: Ident,
    value: Expr,
}

impl Attribute {
    fn parse(attribute: &NodeAttribute) -> Result<Attribute> {
        let NodeAttribute::Attribute(keyed) = attribute else {
            return Err(syn::Error::new(attribute.span(), "expected `name`, `name=value` or `name={value}`"));
        };
        let name = match &keyed.key {
            NodeName::Path(path) => path.path.get_ident().cloned(),
            _ => None,
        }
        .ok_or_else(|| syn::Error::new(keyed.key.span(), "attribute names are builder methods, like `gap`"))?;
        let value = match &keyed.possible_value {
            KeyedAttributeValue::None if WITH_NOTHING.iter().any(|method| name == method) => {
                parse_quote_spanned!(name.span()=> ())
            }
            KeyedAttributeValue::None => parse_quote_spanned!(name.span()=> true),
            KeyedAttributeValue::Value(value) => match &value.value {
                KVAttributeValue::Expr(Expr::Block(block)) if block.attrs.is_empty() && block.label.is_none() => {
                    unbraced(&block.block)
                }
                KVAttributeValue::Expr(expr) => expr.clone(),
                KVAttributeValue::InvalidBraced(invalid) => Expr::Verbatim(invalid.to_token_stream()),
            },
            KeyedAttributeValue::Binding(binding) => {
                return Err(syn::Error::new(binding.span(), "expected `=` and a value"));
            }
        };
        Ok(Attribute { name, value })
    }
}

impl ToTokens for Attribute {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        let name = &self.name;
        match &self.value {
            Expr::Tuple(tuple) if tuple.attrs.is_empty() => {
                let arguments = tuple.elems.iter();
                tokens.extend(quote!(.#name(#(#arguments),*)));
            }
            value => tokens.extend(quote!(.#name(#value))),
        }
    }
}

fn tag_path(element: &NodeElement<Infallible>) -> Result<&ExprPath> {
    if !element.open_tag.generics.params.is_empty() {
        return Err(syn::Error::new(element.open_tag.generics.span(), "tags can't take generics"));
    }
    match element.name() {
        NodeName::Path(path) if path.qself.is_none() => Ok(path),
        name => Err(syn::Error::new(name.span(), "expected a tag name like `column` or a component path")),
    }
}

fn lower_element(element: &NodeElement<Infallible>) -> Result<TokenStream> {
    let path = tag_path(element)?;
    let mut attributes = element.attributes().iter().map(Attribute::parse).collect::<Result<Vec<_>>>()?;
    let Some(tag) = path.path.get_ident() else {
        return component(path, &attributes, &element.children);
    };
    let name = tag.to_string();
    if name == "text" {
        let (content, among) = text_content(&element.children)?;
        return Ok(quote_spanned!(tag.span()=> ::guipui::element::text(#content) #(.child(#among))* #(#attributes)*));
    }
    let arguments = if CONTAINERS.contains(&name.as_str()) {
        Vec::new()
    } else if let Some((_, required)) = WITH_ARGUMENTS.iter().find(|(builtin, _)| *builtin == name) {
        required.iter().map(|argument| take_argument(&mut attributes, tag, argument)).collect::<Result<Vec<_>>>()?
    } else {
        return component(path, &attributes, &element.children);
    };
    let children = children(&element.children)?;
    Ok(quote_spanned!(tag.span()=> ::guipui::element::#tag(#(#arguments),*) #(#attributes)* #(.child(#children))*))
}

fn take_argument(attributes: &mut Vec<Attribute>, tag: &Ident, argument: &str) -> Result<TokenStream> {
    let position = attributes
        .iter()
        .position(|attribute| attribute.name == argument)
        .ok_or_else(|| syn::Error::new(tag.span(), format!("`<{tag}>` needs a `{argument}` attribute")))?;
    Ok(attributes.remove(position).value.into_token_stream())
}

/// The words a text starts with, and then the elements and words after them.
fn text_content(nodes: &[Node]) -> Result<(TokenStream, Vec<TokenStream>)> {
    let children = children(nodes)?;
    let mut runs = children.split_inclusive(|child| matches!(child, Child::Element(_)));
    let mut first = None;
    let mut among = Vec::new();
    for run in runs.by_ref() {
        let (words, element) = match run.split_last() {
            Some((Child::Element(element), words)) => (words, Some(element)),
            _ => (run, None),
        };
        match first {
            None => first = Some(words_of(words)),
            Some(_) if !words.is_empty() => among.push(words_of(words)),
            Some(_) => {}
        }
        among.extend(element.cloned());
    }
    Ok((first.unwrap_or_else(|| words_of(&[])), among))
}

fn words_of(children: &[Child]) -> TokenStream {
    let mut literal = String::new();
    let mut format = String::new();
    let mut values = Vec::new();
    for child in children {
        match child {
            Child::Text(text) => {
                literal.push_str(&text.value());
                format.push_str(&text.value().replace('{', "{{").replace('}', "}}"));
            }
            Child::Value(value) | Child::Element(value) => {
                format.push_str("{}");
                values.push(value);
            }
        }
    }
    if values.is_empty() {
        return LitStr::new(&literal, Span::call_site()).into_token_stream();
    }
    quote!(::std::format!(#format, #(#values),*))
}

fn component(path: &ExprPath, attributes: &[Attribute], nodes: &[Node]) -> Result<TokenStream> {
    let mut function = path.path.clone();
    let mut props = path.path.clone();
    let last = function.segments.last_mut().expect("paths have a segment");
    let name = last.ident.to_string();
    let span = last.ident.span();
    last.ident = Ident::new(&snake_case(&name), span);
    props.segments.last_mut().expect("paths have a segment").ident =
        Ident::new(&format!("{}Props", pascal_case(&name)), span);
    // The key is of the component as a whole, as it is on an element, and isn't one of its props.
    let (keys, props_given): (Vec<&Attribute>, Vec<&Attribute>) =
        attributes.iter().partition(|attribute| attribute.name == "key");
    let keys = keys.iter().map(|Attribute { value, .. }| quote!(.key(#value)));
    let fields = props_given.into_iter().map(|Attribute { name, value }| match value {
        // Converting a number would leave its type ambiguous.
        Expr::Lit(ExprLit { lit: Lit::Int(_) | Lit::Float(_) | Lit::Bool(_) | Lit::Char(_), .. }) | Expr::Unary(_) => {
            quote!(#name: #value)
        }
        value => quote!(#name: ::core::convert::Into::into(#value)),
    });
    let children = children(nodes)?;
    let children = (!children.is_empty()).then(|| {
        let collected = collect(&children);
        quote!(children: #collected,)
    });
    let value = Ident::new("props", Span::mixed_site());
    Ok(quote!({
        // The macro can't know whether every field was given.
        #[allow(clippy::needless_update)]
        let #value = #props { #(#fields,)* #children ..::core::default::Default::default() };
        #function(#value)#(#keys)*
    }))
}
