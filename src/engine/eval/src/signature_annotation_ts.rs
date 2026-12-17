// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! TypeScript written type annotation parsing and comparison against `DeclaredType`.

use archkeel_contract::DeclaredType;

use crate::annotation_core::{all, builtin, split_balanced, wrapped_by, Compared, Delims};

#[derive(Debug, PartialEq, Eq)]
enum TsType {
    Array(Box<TsType>),
    Tuple(Vec<TsType>),
    Union(Vec<TsType>),
    Path(Vec<String>, Vec<TsType>),
    Unknown,
}

/// Compare a declared type with written TypeScript annotation text.
pub(crate) fn compare(declared: &DeclaredType, annotation: &str) -> Compared {
    parse_ts(annotation).map_or(Compared::Unmapped, |found| compare_ts(declared, &found))
}

/// Compare a declared return type with a TypeScript `async` function/method return annotation,
/// unwrapping the syntactic `Promise<T>` wrapper when present.
pub(crate) fn compare_async_return(declared: &DeclaredType, annotation: &str) -> Compared {
    if let Some(inner) = unwrap_promise(annotation) {
        return compare(declared, inner);
    }
    match parse_ts(annotation) {
        Some(found) if ts_other(&found) == Compared::Differ => Compared::Differ,
        _ => Compared::Unmapped,
    }
}

fn strip_outer_parens(mut text: &str) -> &str {
    loop {
        let trimmed = text.trim();
        if wrapped_by(trimmed, '(', ')') {
            text = &trimmed[1..trimmed.len() - 1];
        } else {
            return trimmed;
        }
    }
}

/// Unwrap a top-level `Promise<T>` return annotation into `T`, stripping outer parentheses first.
pub(crate) fn unwrap_promise(raw: &str) -> Option<&str> {
    let trimmed = strip_outer_parens(raw);
    let rest = trimmed.strip_prefix("Promise")?.trim_start();
    let inner_and_close = rest.strip_prefix('<')?;
    let mut depth = 1_i32;
    let mut prev = '<';
    for (idx, ch) in inner_and_close.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' if prev != '=' => {
                depth -= 1;
                if depth == 0 {
                    let tail = inner_and_close[idx + ch.len_utf8()..].trim();
                    return tail.is_empty().then(|| inner_and_close[..idx].trim());
                }
            }
            _ => {}
        }
        prev = ch;
    }
    None
}

fn split_ts(text: &str, sep: char) -> Option<Vec<&str>> {
    split_balanced(text, sep, Delims::TypeScript)
}

fn strip_readonly(text: &str) -> (bool, &str) {
    match text.strip_prefix("readonly") {
        Some(rest) if rest.starts_with(char::is_whitespace) => (true, rest.trim_start()),
        _ => (false, text),
    }
}

fn parse_ts_path(text: &str) -> Option<Vec<String>> {
    let segments: Option<Vec<String>> = text
        .trim()
        .split('.')
        .map(|raw| {
            let s = raw.trim();
            let kw = matches!(
                s,
                "keyof"
                    | "typeof"
                    | "infer"
                    | "is"
                    | "asserts"
                    | "in"
                    | "extends"
                    | "new"
                    | "abstract"
                    | "readonly"
                    | "function"
                    | "class"
                    | "interface"
                    | "type"
                    | "enum"
                    | "import"
                    | "export"
            );
            let valid = !s.is_empty()
                && !kw
                && !s.starts_with(|c: char| c.is_ascii_digit())
                && s.chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '$');
            valid.then(|| s.to_owned())
        })
        .collect();
    segments.filter(|s| !s.is_empty())
}

fn parse_ts(raw: &str) -> Option<TsType> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let union_parts = split_ts(text, '|')?;
    if union_parts.len() > 1 {
        if union_parts.iter().any(|part| part.trim().is_empty()) {
            return None;
        }
        let mut flat = Vec::with_capacity(union_parts.len());
        for part in union_parts {
            match parse_ts(part)? {
                TsType::Union(inner) => flat.extend(inner),
                other => flat.push(other),
            }
        }
        return Some(TsType::Union(flat));
    }
    let (is_readonly, body) = strip_readonly(text);
    if !is_readonly && wrapped_by(body, '(', ')') {
        let inner = body[1..body.len() - 1].trim();
        return (!inner.is_empty()).then(|| parse_ts(inner)).flatten();
    }
    if let Some(elem) = body.strip_suffix("[]").filter(|e| !e.trim().is_empty()) {
        return parse_ts(elem).map(|t| TsType::Array(Box::new(t)));
    }
    if wrapped_by(body, '[', ']') {
        return parse_tuple(&body[1..body.len() - 1]);
    }
    if is_readonly {
        return None;
    }
    if let Some((head, rest)) = body.split_once('<') {
        return parse_generic(head, rest.strip_suffix('>')?);
    }
    if matches!(
        body,
        "any" | "unknown" | "never" | "object" | "symbol" | "bigint" | "Function"
    ) {
        return Some(TsType::Unknown);
    }
    Some(TsType::Path(parse_ts_path(body)?, Vec::new()))
}

fn parse_ts_list(inner: &str) -> Option<Vec<TsType>> {
    let mut parts = split_ts(inner, ',')?;
    if parts.last().is_some_and(|p| p.trim().is_empty()) {
        parts.pop();
    }
    if parts.iter().any(|p| p.trim().is_empty()) {
        return None;
    }
    parts.into_iter().map(parse_ts).collect()
}

fn parse_tuple(raw: &str) -> Option<TsType> {
    let inner = raw.trim();
    if inner.is_empty() {
        return Some(TsType::Tuple(Vec::new()));
    }
    parse_ts_list(inner).map(TsType::Tuple)
}

fn parse_generic(head: &str, inner: &str) -> Option<TsType> {
    let segments = parse_ts_path(head)?;
    let args = parse_ts_list(inner)?;
    (!args.is_empty()).then_some(TsType::Path(segments, args))
}

fn is_nullish(ty: &TsType) -> bool {
    match ty {
        TsType::Path(segs, args) => {
            args.is_empty() && segs.len() == 1 && matches!(segs[0].as_str(), "null" | "undefined")
        }
        TsType::Union(items) => !items.is_empty() && items.iter().all(is_nullish),
        _ => false,
    }
}

fn is_ts_builtin_path(segs: &[String], args: &[TsType]) -> bool {
    let [head] = segs else {
        return false;
    };
    matches!(
        (head.as_str(), args.len()),
        (
            "boolean" | "number" | "string" | "Uint8Array" | "void" | "undefined" | "null",
            0,
        ) | ("Array" | "ReadonlyArray" | "Promise", 1)
            | ("Record" | "Map" | "ReadonlyMap", 2)
    )
}

fn ts_other(found: &TsType) -> Compared {
    match found {
        TsType::Array(_) | TsType::Tuple(_) => Compared::Differ,
        TsType::Path(segs, args) if is_ts_builtin_path(segs, args) => Compared::Differ,
        TsType::Union(items) if !items.iter().any(|i| matches!(i, TsType::Unknown)) => {
            if items.iter().any(is_nullish) || items.iter().all(|i| ts_other(i) == Compared::Differ)
            {
                Compared::Differ
            } else {
                Compared::Unmapped
            }
        }
        _ => Compared::Unmapped,
    }
}

fn ts_builtin_matches(declared_builtin: &str, found: &TsType) -> bool {
    let TsType::Path(segs, args) = found else {
        return false;
    };
    let [head] = segs.as_slice() else {
        return false;
    };
    if !args.is_empty() {
        return false;
    }
    match declared_builtin {
        "bool" => head == "boolean",
        "integer" | "number" => head == "number",
        "text" => head == "string",
        "bytes" => head == "Uint8Array",
        "unit" => matches!(head.as_str(), "void" | "undefined" | "null"),
        _ => false,
    }
}

fn compare_optional_union(inner: &DeclaredType, items: &[TsType]) -> Compared {
    let has_nullish = items.iter().any(is_nullish);
    let others: Vec<&TsType> = items.iter().filter(|item| !is_nullish(item)).collect();
    match (has_nullish, others.as_slice()) {
        (true, [one]) => compare_ts(inner, one),
        (true, _) => Compared::Unmapped,
        (false, _) if items.iter().all(|item| ts_other(item) == Compared::Differ) => {
            Compared::Differ
        }
        (false, _) => Compared::Unmapped,
    }
}

fn compare_union(declared: &DeclaredType, items: &[TsType]) -> Compared {
    match declared {
        DeclaredType::Optional(inner) => compare_optional_union(inner, items),
        DeclaredType::Name(name) if name == "unit" => {
            all(items.iter().map(|item| compare_ts(declared, item)))
        }
        DeclaredType::Result(..) | DeclaredType::Set(_) => Compared::Unmapped,
        _ if items.iter().any(is_nullish)
            && !items.iter().any(|i| matches!(i, TsType::Unknown)) =>
        {
            Compared::Differ
        }
        _ if items.iter().all(|i| ts_other(i) == Compared::Differ)
            && items
                .iter()
                .any(|i| compare_ts(declared, i) == Compared::Differ) =>
        {
            Compared::Differ
        }
        _ => Compared::Unmapped,
    }
}

fn compare_ts(declared: &DeclaredType, found: &TsType) -> Compared {
    match found {
        TsType::Unknown => return Compared::Unmapped,
        TsType::Union(items) => return compare_union(declared, items),
        _ => {}
    }
    match declared {
        DeclaredType::Name(name) if builtin(name).is_some() => {
            if ts_builtin_matches(name, found) {
                Compared::Same
            } else {
                ts_other(found)
            }
        }
        DeclaredType::Name(_) if ts_other(found) == Compared::Differ => Compared::Differ,
        DeclaredType::Name(name) => {
            let expected = name.rsplit('.').next().unwrap_or(name);
            match found {
                TsType::Path(segs, args)
                    if args.is_empty() && segs.last().map(String::as_str) == Some(expected) =>
                {
                    Compared::Same
                }
                _ => Compared::Unmapped,
            }
        }
        DeclaredType::Optional(_) => ts_other(found),
        DeclaredType::List(inner) => match found {
            TsType::Array(elem) => compare_ts(inner, elem),
            TsType::Path(segs, args)
                if segs.len() == 1
                    && matches!(segs[0].as_str(), "Array" | "ReadonlyArray")
                    && args.len() == 1 =>
            {
                compare_ts(inner, &args[0])
            }
            _ => ts_other(found),
        },
        DeclaredType::Map(k, v) => match found {
            TsType::Path(segs, args)
                if segs.len() == 1
                    && matches!(segs[0].as_str(), "Record" | "Map" | "ReadonlyMap")
                    && args.len() == 2 =>
            {
                all([compare_ts(k, &args[0]), compare_ts(v, &args[1])])
            }
            _ => ts_other(found),
        },
        DeclaredType::Tuple(items) => match found {
            TsType::Tuple(got) if got.len() == items.len() => {
                all(items.iter().zip(got).map(|(w, h)| compare_ts(w, h)))
            }
            TsType::Tuple(_) => Compared::Differ,
            _ => ts_other(found),
        },
        DeclaredType::Result(..) | DeclaredType::Set(_) => Compared::Unmapped,
    }
}

#[cfg(test)]
#[path = "../tests/unit/signature_annotation_ts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/signature_annotation_ts_eval_tests.rs"]
mod eval_tests;

#[cfg(test)]
#[path = "../tests/unit/signature_nested_ts_eval_tests.rs"]
mod nested_eval_tests;
