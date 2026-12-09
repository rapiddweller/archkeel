// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The mapping of a declared type to the text of a Python annotation, and the comparison of the two.
//!
//! The comparison reads the annotation as written. It resolves no import and no alias, so a name that
//! it does not know is not mapped: the result is `Unmapped`, never a guessed `Differ`.

use archkeel_contract::DeclaredType;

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

/// The result of one comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Compared {
    /// The annotation is the mapped form of the declared type.
    Same,
    /// The annotation is a proven other type.
    Differ,
    /// The form is outside the mapping table: the cause is `annotation form not mapped`.
    Unmapped,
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
    let parts = split(text, '|')?;
    if parts.len() > 1 {
        return parts
            .iter()
            .map(|part| parse(part))
            .collect::<Option<Vec<_>>>()
            .map(Annotation::Union);
    }
    if let Some((head, rest)) = text.split_once('[') {
        let inner = rest.strip_suffix(']')?;
        let arguments = split(inner, ',')?
            .iter()
            .map(|part| parse(part))
            .collect::<Option<Vec<_>>>()?;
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
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(name);
    Some(bare.to_owned())
}

/// Split at a top-level separator. `None` for an unbalanced text.
fn split(text: &str, separator: char) -> Option<Vec<&str>> {
    let (mut depth, mut start, mut parts) = (0_i32, 0, Vec::new());
    for (index, character) in text.char_indices() {
        match character {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ if character == separator && depth == 0 => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    (depth == 0).then(|| {
        parts.push(&text[start..]);
        parts
    })
}

fn all(results: impl IntoIterator<Item = Compared>) -> Compared {
    let mut found = Compared::Same;
    for result in results {
        match result {
            Compared::Differ => return Compared::Differ,
            Compared::Unmapped => found = Compared::Unmapped,
            Compared::Same => {}
        }
    }
    found
}

fn builtin(name: &str) -> Option<&'static str> {
    Some(match name {
        "bool" => "bool",
        "integer" => "int",
        "number" => "float",
        "text" => "str",
        "bytes" => "bytes",
        "unit" => "None",
        _ => return None,
    })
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
            all(wanted
                .iter()
                .zip(items)
                .map(|(want, item)| compare_in(want, item)))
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
        DeclaredType::Map(key, value) => arguments(&["dict", "Dict"], found, &[key, value]),
        DeclaredType::Tuple(items) => {
            let wanted: Vec<&DeclaredType> = items.iter().collect();
            arguments(&["tuple", "Tuple"], found, &wanted)
        }
        // Python has no declared error channel: a `result` is outside the table.
        DeclaredType::Result(..) => Compared::Unmapped,
    }
}

/// Compare a declared type with the written annotation text.
pub(crate) fn compare(declared: &DeclaredType, annotation: &str) -> Compared {
    parse(annotation).map_or(Compared::Unmapped, |found| compare_in(declared, &found))
}

/// The declared type as text, for a finding.
pub(crate) fn text(declared: &DeclaredType) -> String {
    match declared {
        DeclaredType::Name(name) => name.clone(),
        DeclaredType::Optional(inner) => format!("optional<{}>", text(inner)),
        DeclaredType::List(inner) => format!("list<{}>", text(inner)),
        DeclaredType::Map(key, value) => format!("map<{}, {}>", text(key), text(value)),
        DeclaredType::Result(ok, error) => format!("result<{}, {}>", text(ok), text(error)),
        DeclaredType::Tuple(items) => {
            let inner: Vec<String> = items.iter().map(text).collect();
            format!("tuple<{}>", inner.join(", "))
        }
    }
}

#[cfg(test)]
#[path = "signature_annotation_tests.rs"]
mod tests;
