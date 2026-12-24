// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Start tags that can load another document where its scripts reach the page (AD-4460).
//!
//! The source is the WHATWG HTML Living Standard: the element index
//! (<https://html.spec.whatwg.org/multipage/indices.html#elements-3>), the obsolete `frame` and
//! `frameset` (§16), the valid navigable target names (§7.3.1.7) and the link types (§4.6.7).
//! A child navigable can read its `parent`, and an auxiliary navigable can keep its `opener`.
//! A navigation of the page itself replaces its realm, so it is not in this class.

/// What an element of the index can do with another document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Element {
    /// It creates a child navigable for its document.
    Navigable,
    /// It follows a hyperlink or submits a form in the navigable that `target` names.
    Hyperlink,
    /// It submits its form in the navigable that `formtarget` names.
    Submitter,
    /// Its `rel` tokens state what it fetches.
    Link,
    /// It loads no document into another navigable.
    Inert,
}

/// The elements of the index that create a child navigable, and the obsolete `frame`.
const NAVIGABLE: [&str; 4] = ["embed", "frame", "iframe", "object"];

/// The elements that follow a hyperlink or submit a form in the navigable of `target`.
const HYPERLINK: [&str; 3] = ["a", "area", "form"];

/// The elements that submit their form in the navigable of `formtarget`.
const SUBMITTER: [&str; 2] = ["button", "input"];

/// The other elements of the index, sorted, and the obsolete `frameset`. They load no document
/// into another navigable.
const INERT: [&str; 106] = [
    "abbr",
    "address",
    "article",
    "aside",
    "audio",
    "b",
    "base",
    "bdi",
    "bdo",
    "blockquote",
    "body",
    "br",
    "canvas",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "div",
    "dl",
    "dt",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "i",
    "img",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "main",
    "map",
    "mark",
    "math",
    "menu",
    "meta",
    "meter",
    "nav",
    "noscript",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "picture",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "script",
    "search",
    "section",
    "select",
    "slot",
    "small",
    "source",
    "span",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "svg",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

/// The kind of the element `name`, or `None` for a name outside the index.
fn element(name: &[u8]) -> Option<Element> {
    let name = std::str::from_utf8(name).ok()?;
    if NAVIGABLE.contains(&name) {
        Some(Element::Navigable)
    } else if HYPERLINK.contains(&name) {
        Some(Element::Hyperlink)
    } else if SUBMITTER.contains(&name) {
        Some(Element::Submitter)
    } else if name == "link" {
        Some(Element::Link)
    } else {
        INERT.binary_search(&name).ok().map(|_| Element::Inert)
    }
}

/// Global attributes that carry no URL. An element outside the index may hold only these.
const PLAIN_GLOBALS: [&str; 17] = [
    "accesskey",
    "autofocus",
    "class",
    "dir",
    "draggable",
    "hidden",
    "id",
    "inert",
    "lang",
    "part",
    "role",
    "slot",
    "spellcheck",
    "style",
    "tabindex",
    "title",
    "translate",
];

/// Target names that keep the document in the page's own navigable or an ancestor.
const OWN_TARGETS: [&str; 4] = ["", "_self", "_parent", "_top"];

/// Link types that fetch no document into a navigable (§4.6.7), and common icon types.
const FETCH_ONLY_LINKS: [&str; 23] = [
    "alternate",
    "apple-touch-icon",
    "author",
    "canonical",
    "dns-prefetch",
    "expect",
    "help",
    "icon",
    "license",
    "manifest",
    "mask-icon",
    "modulepreload",
    "next",
    "pingback",
    "preconnect",
    "prefetch",
    "preload",
    "prev",
    "privacy-policy",
    "search",
    "shortcut",
    "stylesheet",
    "terms-of-service",
];

/// True when the start tag `name` with `attributes` (both ASCII lowercase) can load another
/// document whose scripts reach the page. An element outside the index holds when it carries
/// an attribute that can name a URL.
pub(crate) fn loads_document(name: &[u8], attributes: &[(&[u8], &[u8])]) -> bool {
    let value = |wanted: &str| {
        attributes
            .iter()
            .find(|(name, _)| *name == wanted.as_bytes())
            .map(|(_, value)| *value)
    };
    if value("is").is_some() {
        return true;
    }
    match element(name) {
        Some(Element::Navigable) => true,
        // `_blank` implies `noopener` unless `rel` names `opener` (§7.3.1.7).
        Some(Element::Hyperlink) => value("target").is_some_and(|target| match target {
            b"_blank" => has_token(value("rel"), "opener"),
            _ => !own_target(target),
        }),
        Some(Element::Submitter) => value("formtarget").is_some_and(|target| !own_target(target)),
        Some(Element::Link) => value("rel").is_some_and(|rel| {
            tokens(rel).any(|token| {
                !FETCH_ONLY_LINKS
                    .iter()
                    .any(|known| known.as_bytes() == token)
            })
        }),
        Some(Element::Inert) => false,
        None => attributes.iter().any(|(name, _)| {
            !PLAIN_GLOBALS.iter().any(|plain| plain.as_bytes() == *name)
                && !name.starts_with(b"aria-")
        }),
    }
}

/// True for an element of the index that loads no document into another navigable.
pub(crate) fn inert(name: &str) -> bool {
    INERT.binary_search(&name).is_ok()
}

pub(crate) fn plain_attribute(name: &str) -> bool {
    PLAIN_GLOBALS.contains(&name) || name.starts_with("aria-")
}

fn own_target(target: &[u8]) -> bool {
    OWN_TARGETS.iter().any(|own| own.as_bytes() == target)
}

fn has_token(list: Option<&[u8]>, wanted: &str) -> bool {
    list.is_some_and(|list| tokens(list).any(|token| token == wanted.as_bytes()))
}

fn tokens(list: &[u8]) -> impl Iterator<Item = &[u8]> {
    list.split(u8::is_ascii_whitespace)
        .filter(|token| !token.is_empty())
}

#[cfg(test)]
#[path = "../tests/unit/page_documents_tests.rs"]
mod tests;
