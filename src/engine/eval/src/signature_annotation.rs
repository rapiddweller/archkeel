// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The mapping of a declared type to Python or Rust signature text, and the comparison of the two.
//!
//! The comparison reads the annotation as written. It resolves no import and no alias, so a name that
//! it does not know is not mapped: the result is `Unmapped`, never a guessed `Differ`.

use archkeel_contract::DeclaredType;
use archkeel_facts::type_shape::TypeShape;

use crate::type_names::Names;

pub(crate) use crate::annotation_core::short_name;
pub(crate) use crate::annotation_core::Compared;
use crate::annotation_core::{all, builtin, split_balanced, wrapped_by, Delims};

/// The source language syntax used to parse and compare written type annotations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Python,
    Rust,
    TypeScript,
}

/// The language of a comparison and the identity of the declared types that it may need.
#[derive(Clone, Copy)]
pub(crate) struct Dialect<'a> {
    pub(crate) language: Language,
    pub(crate) names: &'a Names<'a>,
}

/// A declared signature that differs from the measured one, at one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MismatchedSignature {
    /// The stable id of this violation.
    pub id: String,
    /// The rule that the signature breaks.
    pub rule: String,
    /// The component that declares the operation.
    pub component: String,
    /// The declared operation.
    pub operation: String,
    /// The component-relative path of the declaration that differs.
    pub declaration: String,
    /// The declared binding of the operation, e.g. `billing.api:charge`, when present.
    pub binding: Option<String>,
    /// The place of the difference: a parameter, `parameters`, `return` or `async`.
    pub place: String,
    /// The declared form, as text.
    pub declared: String,
    /// The measured form, as written.
    pub observed: String,
    /// The evidence of the measured entity.
    pub evidence: Vec<String>,
}

/// A parsed annotation.
#[derive(Debug, PartialEq, Eq)]
enum Annotation {
    Name(String),
    Subscript(String, Vec<Annotation>),
    Union(Vec<Annotation>),
}

/// Python names that stand for one builtin type: a different one is a proven other type.
const BUILTINS: [&str; 9] = [
    "bool", "int", "float", "str", "bytes", "list", "dict", "tuple", "set",
];

fn parse(text: &str) -> Option<Annotation> {
    let text = text.trim();
    let text = text
        .strip_prefix(['"', '\''])
        .and_then(|inner| inner.strip_suffix(['"', '\'']))
        .unwrap_or(text);
    let parts = split_balanced(text, '|', Delims::Brackets)?;
    if parts.len() > 1 {
        let items: Vec<_> = parts.iter().map(|p| parse(p)).collect::<Option<_>>()?;
        return Some(Annotation::Union(items));
    }
    if let Some((head, rest)) = text.split_once('[') {
        let inner = rest.strip_suffix(']')?;
        let mut parts = split_balanced(inner, ',', Delims::Brackets)?;
        // A trailing comma does not change a subscript that already has multiple arguments.
        if parts.len() > 2 && parts.last().is_some_and(|part| part.trim().is_empty()) {
            parts.pop();
        }
        let arguments: Vec<_> = parts.iter().map(|p| parse(p)).collect::<Option<_>>()?;
        return Some(Annotation::Subscript(last(head)?, arguments));
    }
    Some(Annotation::Name(last(text)?))
}

/// A plain dotted name. Only the module prefixes `typing` and `builtins` are dropped: any other dotted name stays
/// whole, so it equals no builtin and no declared name.
fn last(text: &str) -> Option<String> {
    let name = text.trim();
    let valid = !name.is_empty()
        && name
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_'));
    if !valid {
        return None;
    }
    let bare = ["typing.", "builtins."]
        .iter()
        .find_map(|p| name.strip_prefix(p))
        .unwrap_or(name);
    Some(bare.to_owned())
}

fn named(expected: &str, found: &Annotation) -> Compared {
    match found {
        Annotation::Name(name) if name == expected => Compared::Same,
        Annotation::Name(name) if name == "None" || BUILTINS.contains(&name.as_str()) => {
            Compared::Differ
        }
        Annotation::Subscript(head, _) if BUILTINS.contains(&head.as_str()) => Compared::Differ,
        _ => Compared::Unmapped,
    }
}

fn arguments(heads: &[&str], found: &Annotation, wanted: &[&DeclaredType]) -> Compared {
    match found {
        Annotation::Subscript(head, items)
            if heads.contains(&head.as_str()) && items.len() == wanted.len() =>
        {
            all(wanted.iter().zip(items).map(|(w, i)| compare_in(w, i)))
        }
        Annotation::Subscript(head, _) if heads.contains(&head.as_str()) => Compared::Differ,
        Annotation::Name(name) if name == "None" || BUILTINS.contains(&name.as_str()) => {
            Compared::Differ
        }
        Annotation::Subscript(head, _) if BUILTINS.contains(&head.as_str()) => Compared::Differ,
        _ => Compared::Unmapped,
    }
}

fn optional(inner: &DeclaredType, found: &Annotation) -> Compared {
    match found {
        Annotation::Subscript(head, items) if head == "Optional" && items.len() == 1 => {
            compare_in(inner, &items[0])
        }
        Annotation::Subscript(head, items) if head == "Union" => union(inner, items),
        Annotation::Union(items) => union(inner, items),
        Annotation::Name(name) if name == "None" || BUILTINS.contains(&name.as_str()) => {
            Compared::Differ
        }
        _ => Compared::Unmapped,
    }
}

/// `X | None` in any order, with exactly one other member.
fn union(inner: &DeclaredType, items: &[Annotation]) -> Compared {
    let none = |item: &Annotation| matches!(item, Annotation::Name(name) if name == "None");
    let others: Vec<&Annotation> = items.iter().filter(|item| !none(item)).collect();
    match (items.iter().any(none), others.as_slice()) {
        (true, [one]) => compare_in(inner, one),
        (false, _) => Compared::Differ,
        _ => Compared::Unmapped,
    }
}

fn compare_in(declared: &DeclaredType, found: &Annotation) -> Compared {
    match declared {
        // A declared named type has no mapping in this slice: no suffix match and no guess of its identity.
        DeclaredType::Name(name) => {
            builtin(name).map_or(Compared::Unmapped, |python| named(python, found))
        }
        DeclaredType::Optional(inner) => optional(inner, found),
        DeclaredType::List(inner) => arguments(&["list", "List"], found, &[inner]),
        DeclaredType::Set(_) => Compared::Unmapped,
        DeclaredType::Map(key, value) => arguments(&["dict", "Dict"], found, &[key, value]),
        DeclaredType::Tuple(items) => {
            let wanted: Vec<&DeclaredType> = items.iter().collect();
            arguments(&["tuple", "Tuple"], found, &wanted)
        }
        // Python has no declared error channel: a `result` is outside the table.
        DeclaredType::Result(..) => Compared::Unmapped,
    }
}

/// One written type of a measured entity: its text, and the tree that the collector read from it.
#[derive(Clone, Copy)]
pub(crate) struct Written<'a> {
    pub(crate) text: &'a str,
    /// Only TypeScript compares the tree. Python and Rust compare the text.
    pub(crate) shape: Option<&'a TypeShape>,
}

impl<'a> Written<'a> {
    pub(crate) fn text(text: &'a str) -> Self {
        Written { text, shape: None }
    }
}

/// Compare a declared type with a written type for a specific language.
pub(crate) fn compare_for(
    dialect: Dialect<'_>,
    declared: &DeclaredType,
    written: Written<'_>,
) -> Compared {
    match dialect.language {
        Language::Python => compare(declared, written.text),
        Language::Rust => parse_rust(written.text)
            .map_or(Compared::Unmapped, |found| compare_rust(declared, &found)),
        Language::TypeScript => written.shape.map_or(Compared::Unmapped, |shape| {
            ts::compare(declared, shape, dialect.names)
        }),
    }
}

/// Compare a declared type with the written Python annotation text.
pub(crate) fn compare(declared: &DeclaredType, annotation: &str) -> Compared {
    parse(annotation).map_or(Compared::Unmapped, |found| compare_in(declared, &found))
}

#[derive(Debug, PartialEq, Eq)]
enum RustType {
    Unit,
    Slice(Box<RustType>),
    Tuple(Vec<RustType>),
    Path(Vec<String>, Vec<RustType>),
}

fn strip_rust_refs(mut text: &str) -> &str {
    while let Some(rest) = text.trim_start().strip_prefix('&') {
        let mut rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('\'') {
            let end = after
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            if end > 0 {
                rest = after[end..].trim_start();
            }
        }
        if let Some(after) = rest.strip_prefix("mut") {
            if after.starts_with(|c: char| !(c.is_alphanumeric() || c == '_')) {
                rest = after.trim_start();
            }
        }
        text = rest;
    }
    text.trim()
}

fn parse_rust_path(text: &str) -> Option<Vec<String>> {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_prefix("::").unwrap_or(trimmed);
    let segments: Option<Vec<String>> = trimmed
        .split("::")
        .map(|raw| {
            let s = raw.trim();
            let kw = matches!(
                s,
                "impl" | "dyn" | "fn" | "unsafe" | "extern" | "mut" | "ref" | "const"
            );
            let valid = !s.is_empty()
                && !kw
                && !s.starts_with(|c: char| c.is_ascii_digit())
                && s.chars().all(|c| c.is_alphanumeric() || c == '_');
            valid.then(|| s.to_owned())
        })
        .collect();
    segments.filter(|s| !s.is_empty())
}

fn parse_rust(raw: &str) -> Option<RustType> {
    let text = strip_rust_refs(raw);
    let bad = ["impl ", "dyn ", "fn(", "fn ", "unsafe ", "extern "]
        .iter()
        .any(|p| text.starts_with(p));
    if text.is_empty()
        || text.starts_with('*')
        || bad
        || split_balanced(text, '+', Delims::Rust).is_none_or(|p| p.len() > 1)
    {
        return None;
    }
    if text == "()" {
        return Some(RustType::Unit);
    }
    if wrapped_by(text, '(', ')') {
        let inner = text[1..text.len() - 1].trim();
        if inner.is_empty() {
            return Some(RustType::Unit);
        }
        let mut parts = split_balanced(inner, ',', Delims::Rust)?;
        if parts.len() == 1 {
            return parse_rust(parts[0]);
        }
        if parts.last().is_some_and(|p| p.trim().is_empty()) {
            parts.pop();
        }
        let items: Vec<_> = parts.into_iter().map(parse_rust).collect::<Option<_>>()?;
        return Some(RustType::Tuple(items));
    }
    if wrapped_by(text, '[', ']') {
        let inner = text[1..text.len() - 1].trim();
        return (split_balanced(inner, ';', Delims::Rust)?.len() == 1)
            .then(|| parse_rust(inner).map(|t| RustType::Slice(Box::new(t))))
            .flatten();
    }
    if let Some((head, rest)) = text.split_once('<') {
        let segments = parse_rust_path(head)?;
        let mut parts = split_balanced(rest.strip_suffix('>')?, ',', Delims::Rust)?;
        if parts.last().is_some_and(|p| p.trim().is_empty()) {
            parts.pop();
        }
        let args = parts
            .into_iter()
            .map(parse_rust)
            .collect::<Option<Vec<_>>>()?;
        return Some(RustType::Path(segments, args));
    }
    Some(RustType::Path(parse_rust_path(text)?, Vec::new()))
}

fn std_last(segs: &[String]) -> Option<&str> {
    let name = segs.last()?.as_str();
    if matches!(name, "BTreeSet" | "HashSet") {
        return (segs.len() == 1
            || segs == ["std", "collections", name]
            || segs == ["alloc", "collections", "BTreeSet"])
        .then_some(name);
    }
    let ok = segs.len() == 1
        || matches!(
            segs.first().map(String::as_str),
            Some("std" | "core" | "alloc")
        );
    ok.then_some(name)
}

fn rust_other(found: &RustType) -> Compared {
    match found {
        RustType::Unit | RustType::Slice(_) | RustType::Tuple(_) => Compared::Differ,
        RustType::Path(s, a)
            if rust_builtin(found).is_some()
                || matches!(
                    (std_last(s), a.len()),
                    (Some("Option" | "Vec" | "BTreeSet" | "HashSet"), 1)
                        | (Some("HashMap" | "BTreeMap" | "Result"), 2)
                ) =>
        {
            Compared::Differ
        }
        RustType::Path(..) => Compared::Unmapped,
    }
}

fn rust_generic(heads: &[&str], found: &RustType, want: &[&DeclaredType]) -> Compared {
    match found {
        RustType::Path(segs, args) if std_last(segs).is_some_and(|h| heads.contains(&h)) => {
            if args.len() == want.len() {
                return all(want.iter().zip(args).map(|(w, a)| compare_rust(w, a)));
            }
            Compared::Unmapped
        }
        _ => rust_other(found),
    }
}

fn rust_builtin(ty: &RustType) -> Option<&'static str> {
    match ty {
        RustType::Unit => Some("unit"),
        RustType::Slice(e) if matches!(&**e, RustType::Path(s, a) if a.is_empty() && s == &["u8"]) => {
            Some("bytes")
        }
        RustType::Path(segs, args) => match (std_last(segs)?, args.as_slice()) {
            ("bool", []) => Some("bool"),
            (
                "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64"
                | "u128" | "usize",
                [],
            ) => Some("integer"),
            ("f32" | "f64", []) => Some("number"),
            ("String" | "str", []) => Some("text"),
            ("char", []) => Some("char"),
            ("Vec", [RustType::Path(s, a)]) if a.is_empty() && s == &["u8"] => Some("bytes"),
            _ => None,
        },
        _ => None,
    }
}

fn compare_rust(declared: &DeclaredType, found: &RustType) -> Compared {
    match declared {
        DeclaredType::Name(name) if builtin(name).is_some() => {
            if rust_builtin(found) == Some(name.as_str()) {
                return Compared::Same;
            }
            rust_other(found)
        }
        // Two types can have one last name, so the text cannot prove the declared type (#3152).
        DeclaredType::Name(name) => match rust_other(found) {
            Compared::Unmapped if matches!(found, RustType::Path(..)) => Compared::Unproven(
                format!("the text does not prove which `{name}` this is; check the type by hand"),
            ),
            other => other,
        },
        DeclaredType::Optional(inner) => rust_generic(&["Option"], found, &[inner]),
        DeclaredType::List(inner) => match found {
            RustType::Slice(elem) => compare_rust(inner, elem),
            _ => rust_generic(&["Vec"], found, &[inner]),
        },
        DeclaredType::Set(inner) => rust_generic(&["BTreeSet", "HashSet"], found, &[inner]),
        DeclaredType::Map(k, v) => rust_generic(&["HashMap", "BTreeMap"], found, &[k, v]),
        DeclaredType::Result(ok, err) => rust_generic(&["Result"], found, &[ok, err]),
        DeclaredType::Tuple(items) => match found {
            RustType::Tuple(got) if got.len() == items.len() => {
                all(items.iter().zip(got).map(|(w, h)| compare_rust(w, h)))
            }
            RustType::Tuple(_) => Compared::Differ,
            RustType::Unit if items.is_empty() => Compared::Same,
            _ => rust_other(found),
        },
    }
}

/// The declared type as text, for a finding.
pub(crate) fn text(declared: &DeclaredType) -> String {
    match declared {
        DeclaredType::Name(name) => name.clone(),
        DeclaredType::Optional(inner) => format!("optional<{}>", text(inner)),
        DeclaredType::List(inner) => format!("list<{}>", text(inner)),
        DeclaredType::Set(inner) => format!("set<{}>", text(inner)),
        DeclaredType::Map(key, value) => format!("map<{}, {}>", text(key), text(value)),
        DeclaredType::Result(ok, error) => format!("result<{}, {}>", text(ok), text(error)),
        DeclaredType::Tuple(items) => {
            let inner: Vec<String> = items.iter().map(text).collect();
            format!("tuple<{}>", inner.join(", "))
        }
    }
}

/// What one declaration comparison found.
#[derive(Default)]
pub(super) struct Found {
    pub(super) differences: Vec<(String, String, String)>,
    pub(super) unmeasured: Vec<String>,
    pub(super) additional_evidence: Vec<String>,
}

impl Found {
    pub(super) fn differ(&mut self, place: &str, declared: String, observed: &str) {
        self.differences
            .push((place.to_owned(), declared, observed.to_owned()));
    }
}

pub(super) fn annotation_of(
    dialect: Dialect<'_>,
    place: &str,
    declared: &DeclaredType,
    written: Written<'_>,
    found: &mut Found,
) {
    let result = compare_for(dialect, declared, written);
    record_comparison(place, declared, written.text, result, found);
}

pub(super) fn record_comparison(
    place: &str,
    declared: &DeclaredType,
    annotation: &str,
    result: Compared,
    found: &mut Found,
) {
    match result {
        Compared::Same => {}
        Compared::Differ => found.differ(place, text(declared), annotation),
        Compared::Unmapped => found.unmeasured.push(format!(
            "annotation form not mapped: {place} `{annotation}`"
        )),
        Compared::Unproven(cause) => found.unmeasured.push(format!(
            "type identity not proven: {place} `{annotation}`: {cause}"
        )),
    }
}

#[path = "signature_shape_ts.rs"]
pub(crate) mod ts;

#[cfg(test)]
#[path = "../tests/unit/signature_annotation_tests.rs"]
mod tests;
