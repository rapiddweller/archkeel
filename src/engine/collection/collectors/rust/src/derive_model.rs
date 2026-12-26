// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! L-117: these versioned derives emit impl code using their own crate, written field types,
//! and documented helper paths. The identity resolver must prove both registry artifacts.
//! Every helper is checked, including fields and variants. Unlisted keys or opaque values
//! withhold the model. This models written dependencies, not trait dispatch (issue #1004).

use syn::parse::Parser;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Item, Lit, Meta};

pub(crate) struct Known {
    pub package: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub implementation: &'static str,
    pub helpers: &'static [&'static str],
}

/// Reviewed registry implementations: serde/serde_derive 1.0.230 and schemars/_derive 1.2.3.
pub(crate) const KNOWN: &[Known] = &[
    Known {
        package: "serde",
        name: "Serialize",
        version: "1.0.230",
        implementation: "serde_derive",
        helpers: &["serde"],
    },
    Known {
        package: "serde",
        name: "Deserialize",
        version: "1.0.230",
        implementation: "serde_derive",
        helpers: &["serde"],
    },
    Known {
        package: "schemars",
        name: "JsonSchema",
        version: "1.2.3",
        implementation: "schemars_derive",
        helpers: &["serde", "schemars", "validate", "garde"],
    },
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Usage {
    pub path: Vec<String>,
    pub absolute: bool,
    pub complete: bool,
    pub json_extension: bool,
    pub block: bool,
    pub prelude: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Proof {
    Attribute(Usage),
    Derive(Usage),
    Helper {
        namespace: String,
        candidates: Vec<Usage>,
    },
}

#[derive(Default)]
pub(crate) struct Context {
    pub candidates: Vec<Usage>,
    positions: Vec<usize>,
}

impl Context {
    pub(crate) fn before(&self, attribute: usize) -> &[Usage] {
        &self.candidates[..self.positions.partition_point(|&index| index < attribute)]
    }

    pub(crate) fn of(item: &Item, block: bool, prelude: bool) -> Self {
        let attrs = crate::attrs::item_attributes(item);
        if !attrs.iter().any(|a| a.path().is_ident("derive")) {
            return Self::default();
        }
        let mut checked = Check::new();
        checked.visit_item(item);
        let mut positions = Vec::new();
        let candidates = attrs
            .iter()
            .enumerate()
            .filter(|(_, a)| a.path().is_ident("derive"))
            .filter_map(|(index, a)| {
                let paths = super::kinds::list::<syn::Path>(&a.meta)?;
                positions.extend(std::iter::repeat_n(index, paths.len()));
                Some(paths)
            })
            .flatten()
            .map(|path| Usage {
                path: path
                    .segments
                    .iter()
                    .map(|s| crate::tokens::plain(&s.ident))
                    .collect(),
                absolute: path.leading_colon.is_some(),
                complete: checked.complete,
                json_extension: checked.json_extension,
                block,
                prelude,
            })
            .collect();
        Self {
            candidates,
            positions,
        }
    }
}

#[derive(Clone, Copy)]
enum ValueKind {
    Flag,
    Text,
    Path,
    Type,
    Bounds,
    Default,
    Borrow,
    SplitText,
    Extension,
}

/// Sources per key: serde.rs/field-attrs.html#<key>, container-attrs.html#<key>, and
/// variant-attrs.html#<key>; schemars keys: graham.cool/schemars/deriving/attributes/#<key>.
/// `with` is a module for serde and a type for schemars. Both must parse as Rust syntax.
const HELPERS: &[(&str, &str, ValueKind)] = &[
    // https://serde.rs/field-attrs.html#with, #serialize_with, #deserialize_with,
    // #skip_serializing_if, #getter; https://serde.rs/container-attrs.html#crate.
    ("serde", "with serialize_with deserialize_with skip_serializing_if getter crate", ValueKind::Path),
    // https://serde.rs/container-attrs.html#from, #into, #try_from, #remote.
    ("serde", "from into try_from remote", ValueKind::Type),
    // https://serde.rs/container-attrs.html#bound; https://serde.rs/field-attrs.html#bound.
    ("serde", "bound", ValueKind::Bounds),
    // https://serde.rs/field-attrs.html#default--path; https://serde.rs/container-attrs.html#default.
    ("serde", "default", ValueKind::Default),
    // https://serde.rs/container-attrs.html#rename, #rename_all, #rename_all_fields.
    ("serde", "rename rename_all rename_all_fields", ValueKind::SplitText),
    // https://serde.rs/field-attrs.html#alias; https://serde.rs/container-attrs.html#tag, #expecting.
    ("serde", "alias tag content expecting", ValueKind::Text),
    // https://serde.rs/field-attrs.html#skip, #skip_serializing, #skip_deserializing, #flatten;
    // https://serde.rs/container-attrs.html#deny_unknown_fields, #transparent, #field_identifier,
    // #variant_identifier; https://serde.rs/variant-attrs.html#other, #untagged.
    ("serde", "skip skip_serializing skip_deserializing flatten deny_unknown_fields transparent field_identifier variant_identifier other untagged", ValueKind::Flag),
    // https://serde.rs/field-attrs.html#borrow.
    ("serde", "borrow", ValueKind::Borrow),
    // https://graham.cool/schemars/deriving/attributes/#with, #from, #into.
    ("schemars", "with from try_from into", ValueKind::Type),
    // https://graham.cool/schemars/deriving/attributes/#schema_with, #crate, #default.
    ("schemars", "schema_with crate serialize_with skip_serializing_if", ValueKind::Path),
    ("schemars", "default", ValueKind::Default),
    // https://graham.cool/schemars/deriving/attributes/#bound.
    ("schemars", "bound", ValueKind::Bounds),
    // https://graham.cool/schemars/deriving/attributes/#rename, #rename_all, #rename_all_fields.
    ("schemars", "rename rename_all rename_all_fields", ValueKind::SplitText),
    // https://graham.cool/schemars/deriving/attributes/#tag, #title-description.
    ("schemars", "tag content title description", ValueKind::Text),
    ("schemars", "extend", ValueKind::Extension),
    // https://graham.cool/schemars/deriving/attributes/#skip, #flatten, #deny_unknown_fields,
    // #transparent, #inline, #required, #deprecated.
    ("schemars", "skip skip_serializing skip_deserializing flatten deny_unknown_fields transparent untagged inline required deprecated", ValueKind::Flag),
];

fn string(meta: &Meta) -> Option<&syn::LitStr> {
    let Meta::NameValue(pair) = meta else {
        return None;
    };
    let Expr::Lit(syn::ExprLit {
        lit: Lit::Str(value),
        ..
    }) = &pair.value
    else {
        return None;
    };
    Some(value)
}

fn extensions(input: syn::parse::ParseStream<'_>) -> syn::Result<bool> {
    let mut json = false;
    while !input.is_empty() {
        input.parse::<syn::LitStr>()?;
        input.parse::<syn::token::Eq>()?;
        if input.peek(syn::Ident) {
            let call = input.parse::<syn::Macro>()?;
            let mut segments = call.path.segments.iter();
            if call.path.leading_colon.is_some()
                || !segments.next().is_some_and(|s| s.ident == "serde_json")
                || !segments.next().is_some_and(|s| s.ident == "json")
                || segments.next().is_some()
                || serde_json::from_str::<serde_json::Value>(&call.tokens.to_string()).is_err()
            {
                return Err(input.error("expected a literal JSON extension"));
            }
            json = true;
        } else {
            input.parse::<Lit>()?;
        }
        if !input.is_empty() {
            input.parse::<syn::token::Comma>()?;
        }
    }
    Ok(json)
}

fn value(
    kind: ValueKind,
    meta: &Meta,
    found: &mut Vec<crate::tokens::Chain>,
    json: &mut bool,
) -> bool {
    use ValueKind as K;
    if matches!(kind, K::Extension) {
        let Meta::List(list) = meta else {
            return false;
        };
        let Ok(uses_json) = extensions.parse2(list.tokens.clone()) else {
            return false;
        };
        *json |= uses_json;
        return true;
    }
    if matches!(kind, K::Flag | K::Default | K::Borrow) && matches!(meta, Meta::Path(_)) {
        return true;
    }
    if matches!(kind, K::SplitText | K::Bounds) && matches!(meta, Meta::List(_)) {
        return super::kinds::list::<Meta>(meta).is_some_and(|items| {
            items.iter().all(|item| {
                (item.path().is_ident("serialize") || item.path().is_ident("deserialize"))
                    && value(kind, item, found, json)
            })
        });
    }
    let Some(literal) = string(meta) else {
        return false;
    };
    let text = literal.value();
    if !matches!(kind, K::Text | K::SplitText | K::Borrow) && !crate::tokens::bounded_value(&text) {
        return false;
    }
    let mut paths = Paths { literal, found };
    match kind {
        K::Text | K::SplitText | K::Borrow => true,
        K::Path | K::Default => syn::parse_str::<syn::Path>(&text).is_ok_and(|path| {
            paths.visit_path(&path);
            let mut check = Check::new();
            check.visit_path(&path);
            check.complete && !check.json_extension
        }),
        K::Type => syn::parse_str::<syn::Type>(&text).is_ok_and(|ty| {
            paths.visit_type(&ty);
            let mut check = Check::new();
            check.visit_type(&ty);
            check.complete && !check.json_extension
        }),
        K::Bounds => {
            syn::punctuated::Punctuated::<syn::WherePredicate, syn::token::Comma>::parse_terminated
                .parse_str(&text)
                .is_ok_and(|bounds| {
                    let mut check = Check::new();
                    for bound in bounds {
                        paths.visit_where_predicate(&bound);
                        check.visit_where_predicate(&bound);
                    }
                    check.complete && !check.json_extension
                })
        }
        K::Flag | K::Extension => false,
    }
}

struct Paths<'a> {
    literal: &'a syn::LitStr,
    found: &'a mut Vec<crate::tokens::Chain>,
}

impl<'a> Visit<'a> for Paths<'_> {
    fn visit_path(&mut self, path: &'a syn::Path) {
        self.found.push(crate::tokens::Chain {
            names: path
                .segments
                .iter()
                .map(|s| crate::tokens::plain(&s.ident))
                .collect(),
            absolute: path.leading_colon.is_some(),
            metavariable: false,
            span: self.literal.span(),
        });
        visit::visit_path(self, path);
    }
}

enum HelperItem {
    Meta(Box<Meta>),
    Not(syn::Ident),
}

impl syn::parse::Parse for HelperItem {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        if input.peek(syn::token::Not) {
            input.parse::<syn::token::Not>()?;
            Ok(Self::Not(input.parse()?))
        } else {
            Ok(Self::Meta(Box::new(input.parse()?)))
        }
    }
}

pub(crate) fn helper_paths(attr: &Attribute, json: &mut bool) -> Option<Vec<crate::tokens::Chain>> {
    let namespace = attr.path().get_ident()?.to_string();
    let mut found = Vec::new();
    for item in super::kinds::list::<HelperItem>(&attr.meta)? {
        match item {
            HelperItem::Not(ident) => {
                // `schemars` allows `!<serde_keyword>` (e.g. `#[schemars(!default)]`) to unset a
                // serde attribute on the schema without introducing paths or code.
                let key = ident.to_string();
                let known = namespace == "schemars"
                    && (key == "remote"
                        || HELPERS.iter().any(|(ns, keys, _)| {
                            *ns == "schemars" && keys.split_whitespace().any(|k| k == key)
                        }));
                if !known {
                    return None;
                }
            }
            HelperItem::Meta(item) => {
                let key = item.path().get_ident()?.to_string();
                let (_, _, kind) = HELPERS.iter().find(|(ns, keys, _)| {
                    *ns == namespace && keys.split_whitespace().any(|k| k == key)
                })?;
                if !value(*kind, &item, &mut found, json) {
                    return None;
                }
            }
        }
    }
    Some(found)
}

fn lint_cfg_attr_metas(attr: &Attribute) -> Option<Vec<Meta>> {
    let Meta::List(list) = &attr.meta else {
        return None;
    };
    let parts = crate::tokens::split_commas(list.tokens.clone());
    let (_, attrs) = parts.split_first()?;
    if attrs.is_empty() {
        return None;
    }
    attrs
        .iter()
        .map(|part| {
            let stream: proc_macro2::TokenStream = part.iter().cloned().collect();
            let meta = syn::parse2::<Meta>(stream).ok()?;
            let name = meta.path().get_ident()?.to_string();
            matches!(
                name.as_str(),
                "allow"
                    | "warn"
                    | "deny"
                    | "forbid"
                    | "expect"
                    | "must_use"
                    | "inline"
                    | "deprecated"
            )
            .then_some(meta)
        })
        .collect()
}

struct Check {
    complete: bool,
    json_extension: bool,
}

impl Check {
    fn new() -> Self {
        Self {
            complete: true,
            json_extension: false,
        }
    }
}

impl<'a> Visit<'a> for Check {
    fn visit_attribute(&mut self, attr: &'a Attribute) {
        if attr.path().is_ident("cfg_attr") {
            // Inert compiler lint/hint cfg_attr cannot inject derive helpers or alter fields;
            // still inspect parsed meta values for nested macros.
            let Some(metas) = lint_cfg_attr_metas(attr) else {
                self.complete = false;
                return;
            };
            for meta in &metas {
                self.visit_meta(meta);
            }
            return;
        }
        let namespace = attr.path().get_ident().map(ToString::to_string);
        if !namespace.is_some_and(|n| KNOWN.iter().any(|k| k.helpers.contains(&n.as_str()))) {
            return;
        }
        self.complete &= helper_paths(attr, &mut self.json_extension).is_some();
    }
    fn visit_macro(&mut self, _: &'a syn::Macro) {
        self.complete = false;
    }
    fn visit_type(&mut self, ty: &'a syn::Type) {
        if matches!(ty, syn::Type::Verbatim(_)) {
            self.complete = false;
        }
        visit::visit_type(self, ty);
    }
}
