//! The rules an input publishes for its API document (engine ADR 0027,
//! amended 2026-11-28): `Input::__field_rules`, each field's rules a JSON
//! Schema keyword can say, with their messages and the field's
//! transforms, and the input's registration for the OpenAPI modifier.

use proc_macro2::{TokenStream as TokenStream2, TokenTree};
use quote::quote;

use super::checks::{Bound, Check};
use super::rules::{Transform, range_bound, rule_params};
use super::{Field, Rule};
use crate::naming::unraw;

/// The expressions building each field's `FieldRules`.
pub(crate) fn field_rules(fields: &[&Field], krate: &TokenStream2) -> Vec<TokenStream2> {
    let v = quote!(#krate::validate);
    fields
        .iter()
        .map(|f| {
            let field = unraw(&f.ident);
            // A conditional field's rules don't always hold, and a nested
            // input's are its own schema's.
            let published = f.when.is_none() && !f.nested;
            let pushes = f
                .rules
                .iter()
                .zip(&f.messages)
                .filter(|_| published)
                .filter_map(|(rule, message)| {
                    let keywords = keywords(rule, &v);
                    if keywords.is_empty() {
                        return None;
                    }
                    let message = match message {
                        Some(template) => {
                            let params = rule_params(rule, krate);
                            quote!(#v::render(#template, #field, &[#(#params),*]))
                        }
                        None => default_message(rule, &field, &v)?,
                    };
                    Some(quote! {
                        let message: ::std::string::String = #message;
                        #(rules.push(#v::FieldRule { keyword: #keywords, message: message.clone() });)*
                    })
                })
                .collect::<Vec<_>>();
            let transforms = f.transforms.iter().filter_map(|transform| match transform {
                Transform::Builtin(name) if name == "trim" || name == "lowercase" => {
                    Some(name.to_string())
                }
                _ => None,
            });
            quote! {
                #v::FieldRules {
                    field: #field,
                    rules: {
                        #[allow(unused_mut)]
                        let mut rules = ::std::vec::Vec::new();
                        #(#pushes)*
                        rules
                    },
                    transforms: ::std::vec![#(#transforms),*],
                }
            }
        })
        .collect()
}

/// The keywords `rule` states, each a `Keyword` expression; none for a rule
/// only the server checks.
fn keywords(rule: &Rule, v: &TokenStream2) -> Vec<TokenStream2> {
    let k = quote!(#v::Keyword);
    let count = |e: &syn::Expr| quote!((#e) as u64);
    match rule {
        Rule::Length(min, max) => {
            let min = min.iter().map(|e| {
                let n = count(e);
                quote!(#k::MinLength(#n))
            });
            let max = max.iter().map(|e| {
                let n = count(e);
                quote!(#k::MaxLength(#n))
            });
            min.chain(max).collect()
        }
        Rule::NonEmpty => vec![quote!(#k::MinLength(1))],
        Rule::Range(min, max) => {
            let bound = |(e, exclusive): &(syn::Expr, bool)| {
                if *exclusive {
                    quote!(#v::Bound::exclusive((#e) as f64))
                } else {
                    quote!(#v::Bound::inclusive((#e) as f64))
                }
            };
            let min = min.iter().map(|b| {
                let b = bound(b);
                quote!(#k::Minimum(#b))
            });
            let max = max.iter().map(|b| {
                let b = bound(b);
                quote!(#k::Maximum(#b))
            });
            min.chain(max).collect()
        }
        Rule::Email => vec![quote!(#k::Format("email"))],
        Rule::Check(check) => check_keywords(check, &k),
        _ => Vec::new(),
    }
}

/// The keywords of a catalogue rule.
fn check_keywords(check: &Check, k: &TokenStream2) -> Vec<TokenStream2> {
    let pattern = |pattern: String| vec![quote!(#k::Pattern(#pattern))];
    match check {
        Check::Uuid(_) => vec![quote!(#k::Format("uuid"))],
        Check::Ip(Some(4)) => vec![quote!(#k::Format("ipv4"))],
        Check::Ip(Some(6)) => vec![quote!(#k::Format("ipv6"))],
        Check::OneOf {
            values,
            negated: false,
        } => vec![quote!(#k::Enum(::std::vec![#(#values),*]))],
        Check::StartsWith(text) => pattern(format!("^{}", escape(&text.value()))),
        Check::EndsWith(text) => pattern(format!("{}$", escape(&text.value()))),
        Check::Letters {
            digits,
            spaces,
            dashes,
            underscores,
        } => {
            let mut class = String::from("A-Za-z");
            for (on, part) in [
                (*digits, "0-9"),
                (*spaces, "\\s"),
                (*underscores, "_"),
                (*dashes, "-"),
            ] {
                if on {
                    class.push_str(part);
                }
            }
            pattern(format!("^[{class}]+$"))
        }
        Check::Ascii => pattern("^[\\x00-\\x7F]+$".to_owned()),
        Check::HexCode => pattern("^#([0-9A-Fa-f]{3,4}|[0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})$".to_owned()),
        Check::Regex(regex) => pattern(regex.value()),
        Check::Characters { count, bound } => {
            let count = u64::from(*count);
            match bound {
                Bound::Min => vec![quote!(#k::MinLength(#count))],
                Bound::Max => vec![quote!(#k::MaxLength(#count))],
                Bound::Exact => vec![quote!(#k::MinLength(#count)), quote!(#k::MaxLength(#count))],
            }
        }
        // `url` takes a value without a scheme, which `format: uri`
        // refuses; no one `format` names an IP address of either version;
        // the rest only the server checks.
        _ => Vec::new(),
    }
}

/// The server's built-in message for `rule` on `field`, a `String`
/// expression.
fn default_message(rule: &Rule, field: &str, v: &TokenStream2) -> Option<TokenStream2> {
    let usize_bound = |e: &Option<syn::Expr>| match e {
        Some(e) => quote!(::core::option::Option::Some((#e) as usize)),
        None => quote!(::core::option::Option::None),
    };
    Some(match rule {
        Rule::Length(min, max) => {
            let (min, max) = (usize_bound(min), usize_bound(max));
            quote!(#v::length_message(#min, #max))
        }
        Rule::NonEmpty => quote!(::std::string::String::from("must not be empty")),
        Rule::Range(min, max) => {
            let (min, max) = (range_bound(min, v), range_bound(max, v));
            quote!(#v::range_message(#min, #max))
        }
        Rule::Email => quote!(::std::string::String::from("must be a valid email address")),
        Rule::Check(check) => {
            let message = check.message(field);
            quote!(::std::string::String::from(#message))
        }
        _ => return None,
    })
}

/// `text` as a regular expression matching it literally, in both Rust's
/// and ECMA-262's syntax.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\^$.|?*+()[]{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The input's name in the API document: its `#[schema(as = path)]` (its
/// segments joined by `.`, as utoipa writes it), or its own.
pub(crate) fn schema_name(input: &syn::DeriveInput) -> String {
    input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("schema"))
        .find_map(|attr| match &attr.meta {
            syn::Meta::List(list) => renamed(list.tokens.clone()),
            _ => None,
        })
        .unwrap_or_else(|| unraw(&input.ident))
}

/// The path after a top-level `as =` in `tokens`, joined by `.`.
fn renamed(tokens: TokenStream2) -> Option<String> {
    let mut trees = tokens.into_iter().peekable();
    while let Some(tree) = trees.next() {
        let is_as = matches!(&tree, TokenTree::Ident(ident) if ident == "as");
        if !is_as || !matches!(trees.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '=') {
            continue;
        }
        trees.next();
        let mut segments = Vec::new();
        for tree in trees.by_ref() {
            match tree {
                TokenTree::Ident(ident) => segments.push(unraw(&ident)),
                TokenTree::Punct(p) if p.as_char() == ':' => {}
                _ => break,
            }
        }
        return (!segments.is_empty()).then(|| segments.join("."));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_pattern_escapes_what_a_regex_reads() {
        assert_eq!(escape("ab"), "ab");
        assert_eq!(escape("a.b+(c)"), "a\\.b\\+\\(c\\)");
        assert_eq!(escape("https://x-y"), "https://x-y");
    }

    #[test]
    fn a_schema_is_named_by_its_as_path() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[schema(title = "Login", as = auth::Login)]
            struct LoginBody { password: String }
        };
        assert_eq!(schema_name(&input), "auth.Login");
        let input: syn::DeriveInput = syn::parse_quote! {
            #[schema(title = "Login")]
            struct LoginBody { password: String }
        };
        assert_eq!(schema_name(&input), "LoginBody");
    }
}
