// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Plain-text `[patch]`/`[replace]` scanner for `Cargo.toml` (#2914, AD-774); fails closed on ambiguity.

use archkeel_facts::cargo::{CargoCited, CargoOverrides};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Other,
    Patch,
    PatchPkg,
    Replace,
}

fn step(ch: char, q: &mut Option<char>, esc: &mut bool) -> bool {
    if *esc {
        *esc = false;
        return false;
    }
    match *q {
        Some('"') if ch == '\\' => {
            *esc = true;
            false
        }
        Some(open) => {
            if ch == open {
                *q = None;
            }
            false
        }
        None if ch == '"' || ch == '\'' => {
            *q = Some(ch);
            false
        }
        None => true,
    }
}

fn find_outside(s: &str, needle: char) -> Option<usize> {
    let (mut q, mut esc) = (None, false);
    s.char_indices()
        .find(|&(_, c)| step(c, &mut q, &mut esc) && c == needle)
        .map(|(i, _)| i)
}

fn brace_depth(s: &str) -> i32 {
    let (mut d, mut q, mut esc) = (0_i32, None, false);
    for c in s.chars() {
        if step(c, &mut q, &mut esc) {
            d += i32::from(c == '{') - i32::from(c == '}');
        }
    }
    d
}

fn cite(rel: &str, line: i64, excerpt: &str, what: &str) -> CargoCited {
    CargoCited {
        rel: rel.to_owned(),
        line,
        excerpt: excerpt.to_owned(),
        what: what.to_owned(),
    }
}

fn fail_all(out: &mut CargoOverrides, rel: &str, line: i64, ex: &str, what: &str) {
    out.all.get_or_insert_with(|| cite(rel, line, ex, what));
}

fn one(out: &mut CargoOverrides, name: &str, rel: &str, line: i64, ex: &str, what: &str) {
    out.packages
        .entry(name.to_owned())
        .or_insert_with(|| cite(rel, line, ex, what));
}

/// Scan `text` of `rel` for `[patch]` and `[replace]` entries, failing closed on ambiguity.
pub(super) fn scan(rel: &str, text: &str, out: &mut CargoOverrides) {
    let (mut sec, mut pending) = (Section::Other, None::<(i64, String, String)>);
    for (i, raw) in text.lines().enumerate() {
        let (ln, ex) = (i64::try_from(i + 1).unwrap_or(i64::MAX), raw.trim());
        let s = find_outside(raw, '#').map_or(raw, |k| &raw[..k]).trim();
        if let Some((start, sex, mut buf)) = pending.take() {
            buf = format!("{buf} {s}");
            let d = brace_depth(&buf);
            if d > 0 {
                pending = Some((start, sex, buf));
            } else if d < 0 {
                fail_all(out, rel, start, &sex, "An unparseable override");
            } else {
                handle_stmt(sec, rel, &buf, start, &sex, out);
            }
            continue;
        }
        if s.is_empty() {
            continue;
        }
        if s.starts_with('[') {
            sec = parse_header(rel, s, ln, ex, out);
            continue;
        }
        if brace_depth(s) > 0 {
            if sec != Section::Other || s.contains("patch") || s.contains("replace") {
                pending = Some((ln, ex.to_owned(), s.to_owned()));
            }
            continue;
        }
        handle_stmt(sec, rel, s, ln, ex, out);
    }
    if let Some((start, sex, _)) = pending {
        fail_all(out, rel, start, &sex, "An unclosed override");
    }
}

fn parse_header(rel: &str, s: &str, ln: i64, ex: &str, out: &mut CargoOverrides) -> Section {
    let inner = s
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .map(str::trim);
    let Some(inner) = inner else {
        if s.contains("patch") || s.contains("replace") {
            fail_all(out, rel, ln, ex, "An unparseable header");
        }
        return Section::Other;
    };
    if inner.starts_with('[') {
        return Section::Other;
    }
    let Some(p) = split_key(inner) else {
        if inner.contains("patch") || inner.contains("replace") {
            fail_all(out, rel, ln, ex, "An unparseable header");
        }
        return Section::Other;
    };
    match (p[0].as_str(), p.len()) {
        ("replace", 1) => Section::Replace,
        ("replace", _) => {
            set_spec(out, rel, &p[1], ln, ex);
            Section::Other
        }
        ("patch", 2) => Section::Patch,
        ("patch", n) if n >= 3 => {
            one(out, &p[2], rel, ln, ex, "A patch");
            Section::PatchPkg
        }
        ("patch", _) => {
            fail_all(out, rel, ln, ex, "An ambiguous patch");
            Section::Patch
        }
        _ => Section::Other,
    }
}

fn handle_stmt(sec: Section, rel: &str, stmt: &str, ln: i64, ex: &str, out: &mut CargoOverrides) {
    let Some(eq) = find_outside(stmt, '=') else {
        if sec != Section::Other {
            fail_all(out, rel, ln, ex, "An unparseable override");
        }
        return;
    };
    let (lhs, rhs) = (stmt[..eq].trim(), stmt[eq + 1..].trim());
    let Some(p) = split_key(lhs) else {
        if sec != Section::Other || lhs.contains("patch") || lhs.contains("replace") {
            fail_all(out, rel, ln, ex, "An unparseable override key");
        }
        return;
    };
    match (sec, p[0].as_str(), p.len()) {
        (Section::Replace, _, _) => set_spec(out, rel, &p[0], ln, ex),
        (Section::Patch, _, 2) if p[1] == "package" => set_renamed(out, rel, rhs, ln, ex),
        (Section::Patch, _, _) => set_inline(out, rel, &p[0], rhs, ln, ex),
        (Section::PatchPkg, "package", _) => set_renamed(out, rel, rhs, ln, ex),
        (Section::Other, "replace", 2) => set_spec(out, rel, &p[1], ln, ex),
        (Section::Other, "replace", _) => fail_all(out, rel, ln, ex, "An ambiguous replace"),
        (Section::Other, "patch", 3) => set_inline(out, rel, &p[2], rhs, ln, ex),
        (Section::Other, "patch", 4) if p[3] == "package" => set_renamed(out, rel, rhs, ln, ex),
        (Section::Other, "patch", n) if n >= 3 => one(out, &p[2], rel, ln, ex, "A patch"),
        (Section::Other, "patch", _) => fail_all(out, rel, ln, ex, "An ambiguous patch"),
        _ => {}
    }
}

fn split_key(raw: &str) -> Option<Vec<String>> {
    let (mut parts, mut cur, mut q, mut esc) = (Vec::new(), String::new(), None, false);
    for ch in raw.chars() {
        let was_q = q.is_some();
        let outside = step(ch, &mut q, &mut esc);
        if outside && ch == '.' {
            parts.push(std::mem::take(&mut cur).trim().to_owned());
        } else if was_q == q.is_some() && !esc {
            cur.push(ch);
        }
    }
    if q.is_some() || esc {
        return None;
    }
    let last = cur.trim();
    if !last.is_empty() || !parts.is_empty() {
        parts.push(last.to_owned());
    }
    (!parts.is_empty() && parts.iter().all(|p| !p.is_empty())).then_some(parts)
}

fn parse_str(val: &str) -> Option<String> {
    let q = val.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let (rest, mut out, mut esc) = (&val[q.len_utf8()..], String::new(), false);
    for (i, ch) in rest.char_indices() {
        if esc {
            out.push(ch);
            esc = false;
        } else if q == '"' && ch == '\\' {
            esc = true;
        } else if ch == q {
            return (!out.is_empty() && rest[i + ch.len_utf8()..].trim().is_empty()).then_some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn set_renamed(out: &mut CargoOverrides, rel: &str, rhs: &str, ln: i64, ex: &str) {
    match parse_str(rhs) {
        Some(pkg) => one(out, &pkg, rel, ln, ex, "A patch"),
        None => fail_all(out, rel, ln, ex, "A patch rename"),
    }
}

fn set_inline(out: &mut CargoOverrides, rel: &str, key: &str, rhs: &str, ln: i64, ex: &str) {
    let Some(inner) = rhs.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        one(out, key, rel, ln, ex, "A patch");
        return;
    };
    let (mut rest, mut pkg) = (inner, None::<String>);
    while !rest.trim().is_empty() {
        let cut = find_outside(rest, ',').unwrap_or(rest.len());
        let entry = rest[..cut].trim();
        rest = rest.get(cut + 1..).unwrap_or("");
        if entry.is_empty() {
            continue;
        }
        let Some(eq) = find_outside(entry, '=') else {
            fail_all(out, rel, ln, ex, "An ambiguous patch rename");
            return;
        };
        if entry[..eq].trim().trim_matches(|c| c == '"' || c == '\'') == "package" {
            let Some(name) = parse_str(entry[eq + 1..].trim()) else {
                fail_all(out, rel, ln, ex, "An ambiguous patch rename");
                return;
            };
            pkg = Some(name);
            break;
        }
    }
    one(out, pkg.as_deref().unwrap_or(key), rel, ln, ex, "A patch");
}

fn set_spec(out: &mut CargoOverrides, rel: &str, spec: &str, ln: i64, ex: &str) {
    let tail = spec.rsplit_once('#').map_or(spec, |(_, t)| t);
    let name = tail.split([':', '@']).next().unwrap_or("");
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit());
    if plain {
        one(out, name, rel, ln, ex, "A replace");
    } else {
        fail_all(out, rel, ln, ex, "A replace");
    }
}
