// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The browser scope of a part (AD-1420): the files that its entry page loads, transitively.
//!
//! The repository guard of the premise reads each file of the repository outside the scan roots.
//! A part that ships one page to a browser needs only the files that the page loads: a fixture, a
//! tool or a second page that no entry loads is not browser code of this part. A file that the
//! entry loads stays in, whatever its place. The scope is derived, never listed:
//!
//! - the entry page names scripts with `<script src>` and `<link rel="modulepreload" href>`;
//! - a loaded script or module names more files with `import … from`, `export … from`,
//!   `import("…")`, `importScripts("…")` and `new Worker("…")`;
//! - a URL path that starts with `/` is searched in each assets folder, in order; a relative path
//!   is resolved against the URL of the file that names it.
//!
//! A reference that cannot be followed does not narrow the scope: it is the cause of the run
//! (`Closure::incomplete`), and then no global has a native proof.

use std::collections::{BTreeSet, HashSet};

use archkeel_facts::request::BrowserSettings;
use archkeel_snapshot::paths::{dirname, join};
use archkeel_snapshot::Snapshot;
use tree_sitter::Node;

use crate::source_input::classify_file;
use crate::syntax::Parsers;

/// The most files that one entry may load: a run with more is not read.
const BUDGET: usize = 2_000;

/// The files that the entry loads, and why the list may be short.
#[derive(Default)]
pub(crate) struct Closure {
    /// The repository paths of the pages and scripts that the entry loads, sorted.
    pub files: BTreeSet<String>,
    /// The files that a script context loads (`<script src>`, `import`, a worker). The loading
    /// context decides that a file is code, not its name: `/boot.JS` and `/boot.txt` are scripts.
    pub scripts: BTreeSet<String>,
    /// The first reference that the closure could not follow.
    pub incomplete: Option<String>,
}

/// What a loading context makes of a file.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Kind {
    /// A document: the entry, `<iframe>`, `<frame>`, `<embed>`, `<object>`.
    Page,
    /// A script, a module or a worklet: it runs in the document of the page that loads it.
    Script,
    /// A script that a worker or service worker runs: its own URL is the base of its paths.
    Worker,
}

/// How a loader reads the text of a path (AD-1460).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Form {
    /// A URL: `src`, `href`, `importScripts`, `new URL(path, import.meta.url)`. A name such as `a.js` is
    /// relative to the URL of the file that holds it.
    Url,
    /// An ES module specifier (`import`, `export … from`, `import()`). A bare name such as `a.js` is a
    /// package name, which an import map would map: the reader cannot read it.
    Specifier,
    /// A loader that resolves against the document, not the script (`new Worker`,
    /// `serviceWorker.register`, `addModule`).
    Document,
}

/// One file of the closure with the URL that a browser requests it by, how it is loaded, and the URL
/// of the document that it runs in.
struct Loaded {
    rel: String,
    url: String,
    kind: Kind,
    document: String,
}

/// The files that `browser.entry` loads. The closure drops nothing: a file has the kind of its
/// loading context, a reference that cannot be followed holds the run, and a visit is keyed by
/// the file and the URL, because a relative path means what the URL of its file says.
pub(crate) fn closure(
    snapshot: &mut Snapshot,
    parsers: &mut Parsers,
    browser: &BrowserSettings,
) -> Closure {
    let mut found = Closure::default();
    // The entry is served at `/`. That holds only when it sits at the top of an assets folder: a
    // page in a subfolder is served at another URL, and its relative paths mean something else.
    let entry = join(".", &browser.entry);
    let at_top = browser
        .assets
        .iter()
        .any(|folder| join(".", folder) == join(".", dirname(&entry)));
    if !at_top {
        found.incomplete = Some(format!(
            "the browser entry {entry} is not at the top of an assets folder, so its URL is not known"
        ));
    }
    let mut visited: HashSet<(String, String, Kind, String)> = HashSet::new();
    let mut pending = vec![Loaded {
        rel: entry,
        url: "/".to_owned(),
        kind: Kind::Page,
        document: "/".to_owned(),
    }];
    while let Some(file) = pending.pop() {
        if !visited.insert((
            file.rel.clone(),
            file.url.clone(),
            file.kind,
            file.document.clone(),
        )) {
            continue;
        }
        if visited.len() > BUDGET {
            found
                .incomplete
                .get_or_insert_with(|| format!("the browser entry loads more than {BUDGET} files"));
            break;
        }
        if file.kind == Kind::Page && !page_is_read(&file.rel, &mut found.incomplete) {
            continue;
        }
        found.files.insert(file.rel.clone());
        if file.kind != Kind::Page {
            found.scripts.insert(file.rel.clone());
        }
        let Some(data) = snapshot.read(&file.rel) else {
            found.incomplete.get_or_insert_with(|| {
                format!(
                    "the browser file {} cannot be read (over the size limit of a file?)",
                    file.rel
                )
            });
            continue;
        };
        let references = references_of(parsers, &file, &data);
        found.incomplete = found.incomplete.take().or(references.incomplete);
        for (reference, kind, form) in references.found {
            match resolve(snapshot, browser, &file, &reference, (kind, form)) {
                Resolved::File(next) => pending.push(next),
                Resolved::Remote => {}
                Resolved::Missing(cause) => {
                    found
                        .incomplete
                        .get_or_insert(format!("{} loads {reference}, which is {cause}", file.rel));
                }
            }
        }
    }
    found
}

/// Whether a page is read. A medium holds no code and is skipped; a document of another kind
/// holds the run.
fn page_is_read(rel: &str, incomplete: &mut Option<String>) -> bool {
    match page_kind(rel) {
        PageKind::Html => true,
        PageKind::Media => false,
        PageKind::Other => {
            incomplete
                .get_or_insert_with(|| format!("the page {rel} is a document that is not read"));
            false
        }
    }
}

/// What a document file is: a page to read, a medium that holds no code, or a kind that is not read.
enum PageKind {
    Html,
    Media,
    Other,
}

fn page_kind(rel: &str) -> PageKind {
    let lower = rel.to_ascii_lowercase();
    let extension = lower
        .rsplit_once('.')
        .map_or("", |(_, extension)| extension);
    match extension {
        "html" | "htm" | "xhtml" => PageKind::Html,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "ico" | "bmp" => PageKind::Media,
        _ => PageKind::Other,
    }
}

/// What a reference of a loaded file is.
enum Resolved {
    File(Loaded),
    /// A URL outside the repository: the premise covers it, as for any code outside the repository.
    Remote,
    Missing(&'static str),
}

/// The file that a reference names: an absolute URL path against the assets folders, a relative
/// one against the URL of the file that names it.
fn resolve(
    snapshot: &mut Snapshot,
    browser: &BrowserSettings,
    from: &Loaded,
    reference: &str,
    (kind, form): (Kind, Form),
) -> Resolved {
    // A browser strips the white space around an address and reads `\` as `/`.
    let cleaned: String = reference
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .map(|c| if c == '\\' { '/' } else { c })
        .collect();
    let reference = cleaned.split(['?', '#']).next().unwrap_or_default();
    let Some(reference) = percent_decoded(reference) else {
        return Resolved::Missing("an address with a percent escape that is no text");
    };
    let reference = reference.as_str();
    if reference.is_empty() {
        return Resolved::Missing("empty");
    }
    if reference.starts_with("//") || reference.contains("://") || reference.starts_with("data:") {
        return Resolved::Remote;
    }
    // A bare name is a URL relative to its file, except as a module specifier: there it is a package
    // name that an import map would map, and the reader does not read import maps.
    let relative_start = reference.starts_with("./") || reference.starts_with("../");
    if form == Form::Specifier && !reference.starts_with('/') && !relative_start {
        return Resolved::Missing("a bare module specifier that the page does not map");
    }
    let base = if form == Form::Document {
        &from.document
    } else {
        &from.url
    };
    let url = if reference.starts_with('/') {
        join("/", reference)
    } else {
        join(dirname(base), reference)
    };
    let served = url.trim_start_matches('/');
    if served.is_empty() {
        return Resolved::Missing("the root of the page");
    }
    for folder in &browser.assets {
        let rel = join(folder, served);
        if snapshot.is_file(&rel) {
            // A page and a worker script are their own document: a worker's base is its own URL.
            let document = if kind == Kind::Page || kind == Kind::Worker {
                url.clone()
            } else {
                from.document.clone()
            };
            return Resolved::File(Loaded {
                rel,
                url,
                kind,
                document,
            });
        }
    }
    Resolved::Missing("in no assets folder")
}

/// `%41` is `A`: the path that a server looks up. `None` when the escapes are not UTF-8 text.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%' {
            let pair = text.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            at += 3;
        } else {
            out.push(byte);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The references of one loaded file, each with the kind of file that its context loads, and the
/// first one that has no literal path.
struct References {
    found: Vec<(String, Kind, Form)>,
    incomplete: Option<String>,
}

impl References {
    fn script(&mut self, path: String, form: Form) {
        self.found.push((path, Kind::Script, form));
    }

    fn worker(&mut self, path: String, form: Form) {
        self.found.push((path, Kind::Worker, form));
    }

    fn page(&mut self, path: Option<String>) {
        self.found
            .extend(path.map(|path| (path, Kind::Page, Form::Url)));
    }
}

fn references_of(parsers: &mut Parsers, file: &Loaded, data: &[u8]) -> References {
    let rel = file.rel.as_str();
    if file.kind == Kind::Page {
        return page_references(rel, data);
    }
    // A script context makes the file code, whatever its name says.
    let code_suffix = classify_file(rel).filter(|suffix| {
        matches!(
            suffix.source_kind(),
            Some(
                crate::source_input::SourceKind::JavaScript
                    | crate::source_input::SourceKind::TypeScript
            )
        )
    });
    let typescript = code_suffix.is_some_and(|suffix| suffix.parser_typescript());
    let Some((tree, _)) = parsers.parse(typescript, data) else {
        return References {
            found: Vec::new(),
            incomplete: Some(format!("the browser file {rel} cannot be parsed")),
        };
    };
    // A tree with an error node can hide a reference: the file is not read in full.
    if tree.root_node().has_error() {
        return References {
            found: Vec::new(),
            incomplete: Some(format!("the browser file {rel} cannot be parsed in full")),
        };
    }
    let mut found = nothing();
    walk(tree.root_node(), data, rel, &mut found);
    found
}

fn nothing() -> References {
    References {
        found: Vec::new(),
        incomplete: None,
    }
}

/// The text of a string literal without a substitution, or `None`.
fn literal(node: Node<'_>, data: &[u8]) -> Option<String> {
    let text = literal_text(node, data)?;
    // An escape (`\u0077`) can spell another path than the one the reader would look up.
    (!text.contains('\\')).then_some(text)
}

fn literal_text(node: Node<'_>, data: &[u8]) -> Option<String> {
    match node.kind() {
        "string" => {
            let text = std::str::from_utf8(data.get(node.byte_range())?).ok()?;
            let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            text.strip_prefix(quote)?
                .strip_suffix(quote)
                .map(str::to_owned)
        }
        "template_string" if node.named_child_count() == 1 => {
            let text = std::str::from_utf8(data.get(node.byte_range())?).ok()?;
            text.strip_prefix('`')?.strip_suffix('`').map(str::to_owned)
        }
        _ => None,
    }
}

/// The path of a loader that resolves against the document (`new Worker`, `serviceWorker.register`,
/// `addModule`): a literal, which is read against the document, or `new URL("…", import.meta.url)`,
/// which is read against the script. Any other value is no path here.
fn document_path(arguments: Node<'_>, data: &[u8]) -> Option<(String, Form)> {
    let first = arguments.named_child(0)?;
    if let Some(text) = literal(first, data) {
        return Some((text, Form::Document));
    }
    if first.kind() != "new_expression" {
        return None;
    }
    let name = first.child_by_field_name("constructor")?;
    if data.get(name.byte_range()) != Some(b"URL".as_slice()) {
        return None;
    }
    let inner = first.child_by_field_name("arguments")?;
    let base = inner.named_child(1)?;
    (data.get(base.byte_range()) == Some(b"import.meta.url".as_slice()))
        .then(|| literal(inner.named_child(0)?, data))
        .flatten()
        .map(|text| (text, Form::Url))
}

/// Whether `text` names one of `names` as a bare name or as a member of a global object
/// (`window.Worker`, `self.importScripts`, `globalThis.Worker`).
fn is_global_name(text: &[u8], names: &[&str]) -> bool {
    let text = String::from_utf8_lossy(text);
    let bare = [
        "window.",
        "self.",
        "globalThis.",
        "top.",
        "parent.",
        "frames.",
    ]
    .iter()
    .find_map(|prefix| text.strip_prefix(prefix))
    .unwrap_or(&text);
    names.contains(&bare)
}

fn walk(node: Node<'_>, data: &[u8], rel: &str, out: &mut References) {
    let line = node.start_position().row.saturating_add(1);
    match node.kind() {
        "import_statement" | "export_statement" => {
            if let Some(source) = node.child_by_field_name("source") {
                match literal(source, data) {
                    Some(text) => out.script(text, Form::Specifier),
                    None => note(out, rel, line, "a module path that is no literal"),
                }
            }
        }
        "call_expression" => call(node, data, rel, line, out),
        "assignment_expression" | "augmented_assignment_expression" => {
            loading_assignment(node, data, rel, line, out);
        }
        "new_expression" => {
            let named = node
                .child_by_field_name("constructor")
                .and_then(|name| data.get(name.byte_range()));
            if named.is_some_and(|name| is_global_name(name, &["Worker", "SharedWorker"])) {
                match node
                    .child_by_field_name("arguments")
                    .and_then(|arguments| document_path(arguments, data))
                {
                    Some((text, form)) => out.worker(text, form),
                    None => note(
                        out,
                        rel,
                        line,
                        "a worker path that is no literal absolute path",
                    ),
                }
            }
        }
        _ => {}
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, data, rel, out);
    }
}

fn call(node: Node<'_>, data: &[u8], rel: &str, line: usize, out: &mut References) {
    let Some(function) = node.child_by_field_name("function") else {
        return;
    };
    let Some(arguments) = node.child_by_field_name("arguments") else {
        return;
    };
    match (function.kind(), data.get(function.byte_range())) {
        ("import", _) => match arguments
            .named_child(0)
            .and_then(|first| literal(first, data))
        {
            Some(text) => out.script(text, Form::Specifier),
            None => note(out, rel, line, "a dynamic import with no literal path"),
        },
        ("identifier" | "member_expression", Some(name)) if is_global_name(name, &["open"]) => {
            note(out, rel, line, "a window.open call that can load a page");
        }
        ("identifier" | "member_expression", Some(name))
            if is_global_name(name, &["importScripts"]) =>
        {
            let mut cursor = arguments.walk();
            for argument in arguments.named_children(&mut cursor) {
                match literal(argument, data) {
                    Some(text) => out.script(text, Form::Url),
                    None => note(out, rel, line, "an importScripts path that is no literal"),
                }
            }
        }
        ("member_expression", Some(text)) => member_call(text, arguments, data, rel, line, out),
        _ => {}
    }
}

/// The members that carry a URL or markup that a browser loads: a write to one of them in a loaded
/// script can load a file that no entry names (AD-1460).
const LOADING_MEMBERS: [&str; 9] = [
    "innerhtml",
    "outerhtml",
    "srcdoc",
    "src",
    "data",
    "href",
    "action",
    "formaction",
    "codebase",
];

/// Whether `name` is a member that carries a URL or markup (any letter case: an attribute name is
/// not case sensitive).
fn is_loading_member(name: &str) -> bool {
    LOADING_MEMBERS.contains(&name.to_ascii_lowercase().as_str())
}

/// The write of a member that carries a URL or markup, or of `location`, holds the run: nothing is
/// followed. A read of the member holds nothing.
fn loading_assignment(node: Node<'_>, data: &[u8], rel: &str, line: usize, out: &mut References) {
    let Some(left) = node.child_by_field_name("left") else {
        return;
    };
    let property = match left.kind() {
        "member_expression" => left
            .child_by_field_name("property")
            .and_then(|name| data.get(name.byte_range()))
            .map(|name| String::from_utf8_lossy(name).into_owned()),
        "subscript_expression" => left
            .child_by_field_name("index")
            .and_then(|key| literal(key, data)),
        _ => None,
    };
    if property.is_some_and(|name| is_loading_member(&name)) {
        note(
            out,
            rel,
            line,
            "a write of a member that loads (innerHTML, src, srcdoc, data, href, action and the like)",
        );
    }
    let target = String::from_utf8_lossy(data.get(left.byte_range()).unwrap_or_default());
    if writes_location(&target) {
        note(out, rel, line, "a write to location");
    }
}

/// Whether the text of a write target is `location` or a member of it, also through a global object
/// (`window.location.href`, `document.location`).
fn writes_location(target: &str) -> bool {
    let stripped = [
        "window.",
        "self.",
        "globalThis.",
        "top.",
        "parent.",
        "frames.",
        "document.",
    ]
    .iter()
    .find_map(|prefix| target.trim().strip_prefix(prefix))
    .unwrap_or(target.trim());
    stripped == "location" || stripped.starts_with("location.") || stripped.starts_with("location[")
}

/// A call `object.name(…)` that loads code or makes a script: `createElement("script")`,
/// `serviceWorker.register("…")` and `document.write`.
fn member_call(
    text: &[u8],
    arguments: Node<'_>,
    data: &[u8],
    rel: &str,
    line: usize,
    out: &mut References,
) {
    let text = String::from_utf8_lossy(text);
    let name = text.rsplit('.').next().unwrap_or_default();
    match name {
        "createElement" | "createElementNS" => {
            let tag = arguments
                .named_child(usize::from(name == "createElementNS"))
                .and_then(|first| literal(first, data));
            // A tag that loads something, or that the reader cannot read, holds the run.
            match tag.as_deref().map(str::to_ascii_lowercase).as_deref() {
                Some("script") => note(out, rel, line, "a script element that code creates"),
                Some("iframe" | "frame" | "object" | "embed") | None => {
                    note(out, rel, line, "a loading element that code can create");
                }
                Some(_) => {}
            }
        }
        "register" if text.ends_with("serviceWorker.register") => {
            match document_path(arguments, data) {
                Some((path, form)) => out.worker(path, form),
                None => note(
                    out,
                    rel,
                    line,
                    "a service worker path that is no literal absolute path",
                ),
            }
        }
        "addModule" => match document_path(arguments, data) {
            Some((path, form)) => out.script(path, form),
            None => note(
                out,
                rel,
                line,
                "a worklet module path that is no literal absolute path",
            ),
        },
        "write" | "writeln" if text.trim() == format!("document.{name}") => {
            note(out, rel, line, "a document.write that can load a script");
        }
        "insertAdjacentHTML" => note(out, rel, line, "a markup write (insertAdjacentHTML)"),
        "assign" | "replace"
            if text.trim().ends_with("location.assign")
                || text.trim().ends_with("location.replace") =>
        {
            note(out, rel, line, "a location change that can load a page");
        }
        "setAttribute" | "setAttributeNS" => {
            let name = arguments
                .named_child(usize::from(name == "setAttributeNS"))
                .and_then(|first| literal(first, data));
            // A name that is no literal can be any of the members that load.
            if name.is_none_or(|name| is_loading_member(&name)) {
                note(
                    out,
                    rel,
                    line,
                    "a setAttribute of a name that loads or is no literal",
                );
            }
        }
        _ => {}
    }
}

fn note(out: &mut References, rel: &str, line: usize, what: &str) {
    out.incomplete
        .get_or_insert_with(|| format!("{rel}:{line} has {what}"));
}

/// What the elements of a page load: `src` of `<script>`, `<iframe>`, `<frame>` and `<embed>`, `data`
/// of `<object>` and `href` of a modulepreload link. Code in the page (an inline script, an `on…`
/// attribute, a `javascript:` address) is not read, and a `<base>`, an import map and an `srcdoc`
/// change or hide what a path means: each of them holds the run (AD-1460).
fn page_references(rel: &str, data: &[u8]) -> References {
    let text = String::from_utf8_lossy(data);
    let mut out = nothing();
    // A browser decodes a page by its BOM; the reader reads UTF-8 only. A BOM other than UTF-8 and a
    // NUL byte (UTF-16 and UTF-32 text has them) mean that the reader would find no tag.
    let other_bom = data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]);
    if other_bom || data.contains(&0) {
        note(
            &mut out,
            rel,
            1,
            "a page whose encoding the reader cannot read (a BOM that is not UTF-8, or a NUL byte)",
        );
        return out;
    }
    let mut at = 0;
    while let Some(open) = text[at..].find('<').map(|offset| offset + at) {
        // `<` starts a tag only before a letter, `/` or `!`; elsewhere it is text.
        let next = text[open + 1..].chars().next();
        if !next.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!')) {
            at = open + 1;
            continue;
        }
        let (tag, end) = tag_at(&text, open);
        at = end;
        let name: String = tag
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '/')
            .collect::<String>()
            .to_ascii_lowercase();
        let line = text[..open].matches('\n').count().saturating_add(1);
        let attributes = decoded_attributes(
            tag.get(name.len()..).unwrap_or_default(),
            (rel, line),
            &mut out,
        );
        let attribute = |wanted: &str| {
            attributes
                .iter()
                .find(|(key, _)| key == wanted)
                .map(|(_, value)| value.clone())
        };
        hold_page_code(&attributes, rel, line, &mut out);
        match name.as_str() {
            "base" => note(
                &mut out,
                rel,
                line,
                "a <base> element that changes every path",
            ),
            "script" | "style" => {
                let body_end = closing_tag(&text, end, &name);
                at = body_end;
                // The type is its MIME essence: parameters and case do not count.
                let kind = attribute("type").map(|kind| {
                    kind.split(';')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase()
                });
                if name == "style" {
                    continue;
                }
                if kind.as_deref() == Some("importmap") {
                    note(
                        &mut out,
                        rel,
                        line,
                        "an import map that maps names to paths",
                    );
                } else if let Some(src) = attribute("src") {
                    out.script(src, Form::Url);
                } else if !is_data_block(kind.as_deref()) {
                    // The reader does not parse inline code: a browser and the reader could end
                    // the script or read its text differently (AD-1460).
                    note(
                        &mut out,
                        rel,
                        line,
                        "an inline script that the reader does not follow",
                    );
                }
            }
            "iframe" if attribute("srcdoc").is_some() => {
                note(
                    &mut out,
                    rel,
                    line,
                    "an iframe whose page is an srcdoc text",
                );
            }
            "iframe" | "frame" | "embed" => out.page(attribute("src")),
            "object" => out.page(attribute("data")),
            "link"
                if attribute("rel").is_some_and(|rel| {
                    rel.split_ascii_whitespace()
                        .any(|token| token.eq_ignore_ascii_case("modulepreload"))
                }) =>
            {
                out.found
                    .extend(attribute("href").map(|path| (path, Kind::Script, Form::Url)));
            }
            _ => {}
        }
    }
    out
}

/// The attributes of a tag with the character references of each value decoded, as a browser
/// reads them. A reference that the reader does not know holds the run.
fn decoded_attributes(
    tag: &str,
    (rel, line): (&str, usize),
    out: &mut References,
) -> Vec<(String, String)> {
    let mut attributes = attributes(tag);
    for (key, value) in &mut attributes {
        match decode_references(value) {
            Some(decoded) => *value = decoded,
            None => note(
                out,
                rel,
                line,
                &format!("a character reference in {key} that the reader does not know"),
            ),
        }
    }
    attributes
}

/// Whether a decoded attribute value is a `javascript:` address. The address parser removes tab
/// and newline inside the value and the control characters and spaces around it.
fn runs_javascript(value: &str) -> bool {
    let compact: String = value
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    compact
        .trim_start_matches(|c: char| c.is_ascii_control() || c == ' ')
        .to_ascii_lowercase()
        .starts_with("javascript:")
}

/// The value of an attribute with its character references decoded: numeric ones, and the named
/// ones that can spell a script address or type. `None` for a named reference that the reader does
/// not know, because the browser may read it as any text.
fn decode_references(value: &str) -> Option<String> {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(numeric) = rest.strip_prefix('#') {
            let (digits, radix) = match numeric.strip_prefix(['x', 'X']) {
                Some(hex) => (hex, 16),
                None => (numeric, 10),
            };
            let length = digits.chars().take_while(|c| c.is_digit(radix)).count();
            if length == 0 {
                out.push_str("&#");
                rest = numeric;
                continue;
            }
            let code = u32::from_str_radix(&digits[..length], radix).ok();
            out.push(code.and_then(char::from_u32).unwrap_or('\u{fffd}'));
            let tail = &digits[length..];
            rest = tail.strip_prefix(';').unwrap_or(tail);
            continue;
        }
        let length = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        let name = &rest[..length];
        let after = &rest[length..];
        let decoded = match name {
            "amp" | "AMP" => Some('&'),
            "lt" | "LT" => Some('<'),
            "gt" | "GT" => Some('>'),
            "quot" | "QUOT" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "colon" => Some(':'),
            "sol" => Some('/'),
            "bsol" => Some('\\'),
            "period" => Some('.'),
            "comma" => Some(','),
            "semi" => Some(';'),
            "equals" => Some('='),
            "lpar" => Some('('),
            "rpar" => Some(')'),
            "Tab" => Some('\t'),
            "NewLine" => Some('\n'),
            _ => None,
        };
        match (decoded, after.strip_prefix(';')) {
            (Some(c), Some(tail)) => {
                out.push(c);
                rest = tail;
            }
            // `&amp` without `;` is a reference too, unless the value goes on with `=` or a letter.
            (Some(c), None)
                if matches!(name, "amp" | "lt" | "gt" | "quot" | "nbsp")
                    && !after.starts_with('=') =>
            {
                out.push(c);
                rest = after;
            }
            // A name with `;` that is not in the table can be any text; `&x` without `;` is text.
            (None, Some(_)) if length > 0 => return None,
            _ => {
                out.push('&');
            }
        }
    }
    out.push_str(rest);
    Some(out)
}

/// An `on…` attribute and a `javascript:` address run code that the reader does not parse: they
/// hold the run.
fn hold_page_code(attributes: &[(String, String)], rel: &str, line: usize, out: &mut References) {
    for (key, value) in attributes {
        if key.starts_with("on") && !value.trim().is_empty() {
            note(
                out,
                rel,
                line,
                "an event handler that the reader does not follow",
            );
        } else if runs_javascript(value) {
            note(
                out,
                rel,
                line,
                "a javascript: address that the reader does not follow",
            );
        }
    }
}

/// Where the body of a `<script>` or `<style>` element that starts at `from` ends: at `</name`
/// followed by white space, `/` or `>`, as the HTML tokenizer ends it.
fn closing_tag(text: &str, from: usize, name: &str) -> usize {
    let lower = text[from..].to_ascii_lowercase();
    let closing = format!("</{name}");
    let mut at = 0;
    while let Some(found) = lower[at..].find(&closing).map(|offset| offset + at) {
        let after = lower[found + closing.len()..].chars().next();
        if after.is_none_or(|c| matches!(c, '\t' | '\n' | '\u{c}' | '\r' | ' ' | '/' | '>')) {
            return from + found;
        }
        at = found + closing.len();
    }
    text.len()
}

/// The tag that starts at `open` (without `<` and `>`) and the place after it. A quoted attribute
/// value can hold `>`, and a comment holds no tag.
fn tag_at(text: &str, open: usize) -> (&str, usize) {
    if text[open..].starts_with("<!--") {
        let end = text[open..]
            .find("-->")
            .map_or(text.len(), |offset| open + offset + 3);
        return ("", end);
    }
    let mut quote: Option<char> = None;
    let mut previous = ' ';
    for (offset, c) in text[open + 1..].char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') && previous == '=' => quote = Some(c),
            None if c == '>' => {
                let end = open + 1 + offset;
                return (&text[open + 1..end], end + 1);
            }
            None => {}
        }
        if !c.is_whitespace() {
            previous = c;
        }
    }
    (&text[open + 1..], text.len())
}

/// A script type that makes the element a data block, which a browser never runs. Only these
/// types are known to hold no code: the list of the types that run is long and moves (`text/jscript`,
/// `application/x-javascript`, `text/livescript` and more), so any other type, and no type, hold.
fn is_data_block(kind: Option<&str>) -> bool {
    matches!(
        kind,
        Some(
            "application/json"
                | "application/ld+json"
                | "speculationrules"
                | "text/plain"
                | "text/html"
                | "text/template"
                | "text/x-template"
                | "text/x-handlebars-template"
        )
    )
}

/// The `name=value` pairs of a tag: a name is lower case, a value may be quoted or bare.
fn attributes(text: &str) -> Vec<(String, String)> {
    let mut chars = text.chars().peekable();
    let mut pairs = Vec::new();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == '/').is_some() {}
        let mut key = String::new();
        while let Some(c) = chars.next_if(|c| !c.is_whitespace() && !matches!(*c, '=' | '/')) {
            key.push(c.to_ascii_lowercase());
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let mut value = String::new();
        if chars.next_if_eq(&'=').is_some() {
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
            value = match chars.next_if(|c| matches!(*c, '"' | '\'')) {
                Some(quote) => {
                    let quoted: String = chars.by_ref().take_while(|c| *c != quote).collect();
                    quoted
                }
                None => std::iter::from_fn(|| chars.next_if(|c| !c.is_whitespace())).collect(),
            };
        }
        if key.is_empty() {
            return pairs;
        }
        pairs.push((key, value));
    }
}

#[cfg(test)]
#[path = "browser_entry_tests.rs"]
mod tests;
