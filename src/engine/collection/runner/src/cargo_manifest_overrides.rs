// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Plain-text scanner for `[patch]` and `[replace]` overrides in `Cargo.toml` (#2914, AD-774).
//!
//! No TOML parser is used on `Cargo.toml`. Any ambiguous or malformed `[patch]`/`[replace]`
//! syntax fails closed by setting `CargoOverrides.all` so lock-based proofs are withheld.

use archkeel_facts::cargo::{CargoCited, CargoOverrides};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Other,
    Patch,
    PatchPackage,
    Replace,
}

/// Scan `text` of `rel` for `[patch]` and `[replace]` entries, failing closed on ambiguity.
pub(super) fn scan(rel: &str, text: &str, found: &mut CargoOverrides) {
    let mut section = Section::Other;
    let mut pending: Option<(i64, String, String)> = None;
    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = i64::try_from(idx + 1).unwrap_or(i64::MAX);
        let stripped = strip_toml_comment(raw_line).trim();
        if let Some((start_line, excerpt, mut buf)) = pending.take() {
            buf.push(' ');
            buf.push_str(stripped);
            if brace_depth(&buf) > 0 {
                pending = Some((start_line, excerpt, buf));
                continue;
            }
            if brace_depth(&buf) < 0 {
                fail_all(found, rel, start_line, &excerpt, "An unparseable override");
                continue;
            }
            handle_assignment(section, rel, &buf, start_line, &excerpt, found);
            continue;
        }
        if stripped.is_empty() {
            continue;
        }
        if stripped.starts_with('[') {
            section = parse_header(rel, stripped, line_no, raw_line.trim(), found);
            continue;
        }
        if brace_depth(stripped) > 0 {
            let interested = section != Section::Other
                || split_assignment(stripped)
                    .and_then(|(lhs, _)| split_toml_key_path(lhs.trim()))
                    .and_then(|parts| parts.into_iter().next())
                    .is_some_and(|head| head == "patch" || head == "replace")
                || stripped.contains("patch")
                || stripped.contains("replace");
            if interested {
                pending = Some((line_no, raw_line.trim().to_owned(), stripped.to_owned()));
            }
            continue;
        }
        handle_assignment(section, rel, stripped, line_no, raw_line.trim(), found);
    }
    if let Some((start_line, excerpt, _)) = pending {
        fail_all(found, rel, start_line, &excerpt, "An unclosed override");
    }
}

fn handle_assignment(
    section: Section,
    rel: &str,
    stmt: &str,
    line_no: i64,
    excerpt: &str,
    found: &mut CargoOverrides,
) {
    let Some((lhs, rhs)) = split_assignment(stmt) else {
        if section != Section::Other {
            fail_all(found, rel, line_no, excerpt, "An unparseable override");
        }
        return;
    };
    let Some(parts) = split_toml_key_path(lhs.trim()) else {
        if section != Section::Other || lhs.contains("patch") || lhs.contains("replace") {
            fail_all(found, rel, line_no, excerpt, "An unparseable override key");
        }
        return;
    };
    match section {
        Section::Replace => set_spec(found, rel, &parts[0], line_no, excerpt),
        Section::Patch => handle_patch_entry(&parts, rhs, rel, line_no, excerpt, found),
        Section::PatchPackage => handle_patch_pkg_entry(&parts, rhs, rel, line_no, excerpt, found),
        Section::Other => handle_dotted(&parts, rhs, rel, line_no, excerpt, found),
    }
}

fn handle_patch_entry(
    parts: &[String],
    rhs: &str,
    rel: &str,
    line_no: i64,
    excerpt: &str,
    found: &mut CargoOverrides,
) {
    if parts.is_empty() {
        fail_all(found, rel, line_no, excerpt, "An empty patch key");
        return;
    }
    if parts.len() == 2 && parts[1] == "package" {
        match parse_string_value(rhs.trim()) {
            Some(pkg) => set_one(found, &pkg, cited(rel, line_no, excerpt, "A patch")),
            None => fail_all(found, rel, line_no, excerpt, "A patch rename"),
        }
        return;
    }
    let name = match extract_inline_package(rhs) {
        InlinePackage::Named(pkg) => pkg,
        InlinePackage::None => parts[0].clone(),
        InlinePackage::Ambiguous => {
            fail_all(found, rel, line_no, excerpt, "An ambiguous patch rename");
            return;
        }
    };
    set_one(found, &name, cited(rel, line_no, excerpt, "A patch"));
}

fn handle_patch_pkg_entry(
    parts: &[String],
    rhs: &str,
    rel: &str,
    line_no: i64,
    excerpt: &str,
    found: &mut CargoOverrides,
) {
    if parts.first().map(String::as_str) != Some("package") {
        return;
    }
    match parse_string_value(rhs.trim()) {
        Some(pkg) => set_one(found, &pkg, cited(rel, line_no, excerpt, "A patch")),
        None => fail_all(found, rel, line_no, excerpt, "A patch rename"),
    }
}

fn handle_dotted(
    parts: &[String],
    rhs: &str,
    rel: &str,
    line_no: i64,
    excerpt: &str,
    found: &mut CargoOverrides,
) {
    let first = parts.first().map(String::as_str);
    if first == Some("replace") {
        if parts.len() == 2 {
            set_spec(found, rel, &parts[1], line_no, excerpt);
        } else {
            fail_all(found, rel, line_no, excerpt, "An ambiguous replace");
        }
        return;
    }
    if first != Some("patch") {
        return;
    }
    if parts.len() == 3 {
        let name = match extract_inline_package(rhs) {
            InlinePackage::Named(pkg) => pkg,
            InlinePackage::None => parts[2].clone(),
            InlinePackage::Ambiguous => {
                fail_all(found, rel, line_no, excerpt, "An ambiguous patch rename");
                return;
            }
        };
        set_one(found, &name, cited(rel, line_no, excerpt, "A patch"));
    } else if parts.len() == 4 && parts[3] == "package" {
        match parse_string_value(rhs.trim()) {
            Some(pkg) => set_one(found, &pkg, cited(rel, line_no, excerpt, "A patch")),
            None => fail_all(found, rel, line_no, excerpt, "A patch rename"),
        }
    } else if parts.len() >= 3 {
        set_one(found, &parts[2], cited(rel, line_no, excerpt, "A patch"));
    } else {
        fail_all(found, rel, line_no, excerpt, "An ambiguous patch");
    }
}

fn parse_header(
    rel: &str,
    line: &str,
    line_no: i64,
    excerpt: &str,
    found: &mut CargoOverrides,
) -> Section {
    let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        if line.contains("patch") || line.contains("replace") {
            fail_all(found, rel, line_no, excerpt, "An unparseable header");
        }
        return Section::Other;
    };
    let inner = inner.trim();
    if inner.starts_with('[') {
        return Section::Other;
    }
    let Some(parts) = split_toml_key_path(inner) else {
        if inner.contains("patch") || inner.contains("replace") {
            fail_all(found, rel, line_no, excerpt, "An unparseable header");
        }
        return Section::Other;
    };
    match parts.first().map(String::as_str) {
        Some("replace") if parts.len() == 1 => Section::Replace,
        Some("replace") => {
            if let Some(spec) = parts.get(1) {
                set_spec(found, rel, spec, line_no, excerpt);
            } else {
                fail_all(found, rel, line_no, excerpt, "An ambiguous replace");
            }
            Section::Other
        }
        Some("patch") if parts.len() == 2 => Section::Patch,
        Some("patch") if parts.len() >= 3 => {
            set_one(found, &parts[2], cited(rel, line_no, excerpt, "A patch"));
            Section::PatchPackage
        }
        Some("patch") => {
            fail_all(found, rel, line_no, excerpt, "An ambiguous patch");
            Section::Patch
        }
        _ => Section::Other,
    }
}

/// Strip a `#` comment only outside single/double quotes (preserving URLs like `repo#pkg:1.0`).
fn strip_toml_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some('"') if ch == '\\' => escaped = true,
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '#' => return &line[..idx],
            None => {}
        }
    }
    line
}

fn brace_depth(text: &str) -> i32 {
    let mut depth = 0_i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some('"') if ch == '\\' => escaped = true,
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '{' => depth += 1,
            None if ch == '}' => depth -= 1,
            None => {}
        }
    }
    depth
}

fn split_assignment(stmt: &str) -> Option<(&str, &str)> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in stmt.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some('"') if ch == '\\' => escaped = true,
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '=' => return Some((&stmt[..idx], &stmt[idx + 1..])),
            None => {}
        }
    }
    None
}

/// Split a TOML dotted key path (`patch."https://a.b/c".serde`) outside quotes.
fn split_toml_key_path(raw: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in raw.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match quote {
            Some('"') if ch == '\\' => escaped = true,
            Some(q) if ch == q => quote = None,
            Some(_) => current.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '.' => parts.push(std::mem::take(&mut current).trim().to_owned()),
            None => current.push(ch),
        }
    }
    if quote.is_some() || escaped {
        return None;
    }
    let last = current.trim();
    if !last.is_empty() || !parts.is_empty() {
        parts.push(last.to_owned());
    }
    (!parts.is_empty() && parts.iter().all(|p| !p.is_empty())).then_some(parts)
}

fn parse_string_value(val: &str) -> Option<String> {
    let first = val.chars().next()?;
    if first != '"' && first != '\'' {
        return None;
    }
    let rest = &val[first.len_utf8()..];
    let mut out = String::new();
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if first == '"' && ch == '\\' {
            escaped = true;
        } else if ch == first {
            let trailing = rest[idx + ch.len_utf8()..].trim();
            return (!out.is_empty() && trailing.is_empty()).then_some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

enum InlinePackage {
    Named(String),
    None,
    Ambiguous,
}

fn extract_inline_package(rhs: &str) -> InlinePackage {
    let trimmed = rhs.trim();
    let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return InlinePackage::None;
    };
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0;
    for (idx, ch) in inner.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some('"') if ch == '\\' => escaped = true,
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == ',' => match inline_package_field(&inner[start..idx]) {
                InlinePackage::None => start = idx + 1,
                other => return other,
            },
            None => {}
        }
    }
    inline_package_field(&inner[start..])
}

fn inline_package_field(entry: &str) -> InlinePackage {
    let entry = entry.trim();
    if entry.is_empty() {
        return InlinePackage::None;
    }
    let Some((lhs, rhs)) = split_assignment(entry) else {
        return InlinePackage::Ambiguous;
    };
    let key = lhs.trim().trim_matches(|c| c == '"' || c == '\'');
    if key != "package" {
        return InlinePackage::None;
    }
    match parse_string_value(rhs.trim()) {
        Some(pkg) => InlinePackage::Named(pkg),
        None => InlinePackage::Ambiguous,
    }
}

fn package_of_spec(spec: &str) -> Option<&str> {
    let tail = spec.rsplit_once('#').map_or(spec, |(_, tail)| tail);
    let name = tail.split([':', '@']).next()?;
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit());
    plain.then_some(name)
}

fn set_spec(found: &mut CargoOverrides, rel: &str, spec: &str, line_no: i64, excerpt: &str) {
    let c = cited(rel, line_no, excerpt, "A replace");
    match package_of_spec(spec) {
        Some(name) => set_one(found, name, c),
        None => {
            found.all.get_or_insert(c);
        }
    }
}

fn cited(rel: &str, line: i64, excerpt: &str, what: &str) -> CargoCited {
    CargoCited {
        rel: rel.to_owned(),
        line,
        excerpt: excerpt.to_owned(),
        what: what.to_owned(),
    }
}

fn set_one(found: &mut CargoOverrides, name: &str, c: CargoCited) {
    found.packages.entry(name.to_owned()).or_insert(c);
}

fn fail_all(found: &mut CargoOverrides, rel: &str, line: i64, excerpt: &str, what: &str) {
    found
        .all
        .get_or_insert_with(|| cited(rel, line, excerpt, what));
}
