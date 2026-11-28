// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the browser scope of a part (AD-1420). `src/a.ts` reads `window.open` and `Math.max`.
// Without an entry, every script of the repository outside `src` is a possible writer. With an
// entry, only the files that the entry page loads are: a fixture that no entry loads is not code
// of the browser, and a file that the entry loads stays in. A reference that cannot be followed
// never narrows the scope: it holds every global and names the reference.

use archkeel_facts::request::BrowserSettings;
use archkeel_snapshot::test_tree::Tree;

use crate::collect::collect;
use crate::collect::tests::{provenance, request};
use crate::syntax::Parsers;

const A: &str =
    "window.open();\nwindow.close();\nwindow.print();\nexport const m = Math.max(1, 2);\n";
const PAGE: &str = "<!doctype html><script src=\"/boot.js\"></script>";

/// The titles of the gaps that withhold a global, for a page `web/index.html` that is the entry
/// when `browser` is set, and for the files of `outside`.
fn withheld(outside: &[(&str, &str)], browser: bool) -> Vec<String> {
    let mut files = vec![
        ("tsconfig.json", "{}"),
        ("src/a.ts", A),
        ("web/index.html", PAGE),
    ];
    files.extend_from_slice(outside);
    let tree = Tree::new(&files);
    let mut request = request(&tree, true);
    if browser {
        request.resolver.browser = Some(BrowserSettings {
            entry: "web/index.html".to_owned(),
            assets: vec!["web".to_owned()],
        });
    }
    collect(&request, provenance())
        .gaps
        .iter()
        .filter(|gap| gap.title.starts_with("Script global "))
        .map(|gap| gap.title.clone())
        .collect()
}

fn holds(titles: &[String], name: &str) -> bool {
    titles
        .iter()
        .any(|title| title.starts_with(&format!("Script global {name} ")))
}

const WRITES_OPEN: &str = "window.open = () => 1;\n";
const WRITES_CLOSE: &str = "window.close = () => 1;\n";

#[test]
fn a_file_that_the_entry_loads_is_browser_code_and_one_that_no_entry_loads_is_not() {
    let outside = [
        ("web/boot.js", WRITES_OPEN),
        ("tools/other.js", WRITES_CLOSE),
    ];
    let without = withheld(&outside, false);
    assert!(
        holds(&without, "open") && holds(&without, "close"),
        "control: both count"
    );
    let with = withheld(&outside, true);
    assert!(holds(&with, "open"), "the loaded writer stays in: {with:?}");
    assert!(
        !holds(&with, "close"),
        "the file no entry loads is out: {with:?}"
    );
}

#[test]
fn the_closure_follows_imports_and_relative_paths_transitively() {
    let boot = "import './js/main.js';\n";
    let main = "import './deep.js';\n";
    let outside = [
        ("web/boot.js", boot),
        ("web/js/main.js", main),
        ("web/js/deep.js", WRITES_OPEN),
        ("web/deep.js", WRITES_CLOSE),
    ];
    let with = withheld(&outside, true);
    assert!(
        holds(&with, "open"),
        "deep.js next to main.js is reached: {with:?}"
    );
    assert!(
        !holds(&with, "close"),
        "./deep.js is relative to /js/main.js: {with:?}"
    );
}

#[test]
fn an_unloaded_dynamic_and_worker_reference_are_followed_when_they_have_a_literal() {
    let boot = "import('/lazy.js');\nnew Worker(new URL('./w.js', import.meta.url));\n\
                importScripts('/legacy.js');\n";
    let outside = [
        ("web/boot.js", boot),
        ("web/lazy.js", WRITES_OPEN),
        ("web/w.js", "self.close = () => 1;\n"),
        ("web/legacy.js", "window.print = () => 1;\n"),
    ];
    let with = withheld(&outside, true);
    for name in ["open", "close", "print"] {
        assert!(
            holds(&with, name),
            "{name} is written by a loaded file: {with:?}"
        );
    }
}

#[test]
fn a_reference_that_cannot_be_followed_holds_every_global_and_never_narrows() {
    for (boot, cause) in [
        ("import '/missing.js';\n", "missing.js"),
        ("import('/a' + x);\n", "dynamic import with no literal path"),
        ("import 'lodash';\n", "bare name"),
        ("import '../../escape.js';\n", "in no assets folder"),
    ] {
        let titles = withheld(&[("web/boot.js", boot)], true);
        let held = titles
            .iter()
            .find(|title| title.starts_with("Script global Math has no native proof"));
        assert!(held.is_some(), "{boot}: Math is held: {titles:?}");
        let all = held.unwrap_or(&titles[0]);
        assert!(all.contains(cause), "{boot}: the cause is named: {all}");
    }
}

#[test]
fn a_remote_script_is_covered_by_the_premise_and_not_followed() {
    let page = "<script src=\"https://cdn.example/x.js\"></script>";
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", A),
        ("web/index.html", page),
    ]);
    let mut request = request(&tree, true);
    request.resolver.browser = Some(BrowserSettings {
        entry: "web/index.html".to_owned(),
        assets: vec!["web".to_owned()],
    });
    let facts = collect(&request, provenance());
    assert!(!facts
        .gaps
        .iter()
        .any(|gap| gap.title.starts_with("Script global ")));
}

#[test]
fn the_page_reads_script_iframe_and_modulepreload_and_not_data_attributes() {
    let page = "<script data-src='/no.js'></script><script SRC=/yes.js defer></script>\
                <link rel=modulepreload href='/pre.js'><link rel=stylesheet href='/c.css'>\
                <iframe src=/frame.html></iframe><script>inline()</script>";
    let found = super::page_references(&mut Parsers::new(), "p.html", page.as_bytes());
    let paths: Vec<&str> = found.found.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(paths, ["/yes.js", "/pre.js", "/frame.html"]);
    assert!(found.incomplete.is_none());
}

#[test]
fn a_base_element_and_an_import_map_hold_every_global_because_they_change_what_a_path_means() {
    for page in [
        "<base href=/other/><script src=/boot.js></script>",
        "<script type=importmap>{\"imports\":{}}</script><script src=/boot.js></script>",
    ] {
        let found = super::page_references(&mut Parsers::new(), "p.html", page.as_bytes());
        assert!(found.incomplete.is_some(), "{page}");
    }
}

#[test]
fn code_that_makes_a_script_or_registers_a_worker_is_followed_or_holds_every_global() {
    // A script that a loaded file creates can load any file: the scope never narrows past it.
    for (boot, cause) in [
        (
            "document.createElement('script').src = '/x.js';\n",
            "script element that code creates",
        ),
        (
            "document.createElementNS(ns, 'script');\n",
            "script element that code creates",
        ),
        (
            "document.write('<script src=/x.js></script>');\n",
            "document.write",
        ),
        (
            "navigator.serviceWorker.register(path);\n",
            "service worker path that is no literal",
        ),
    ] {
        let titles = withheld(&[("web/boot.js", boot)], true);
        let held = titles
            .iter()
            .find(|title| title.starts_with("Script global Math has no native proof"));
        assert!(held.is_some(), "{boot}: Math is held: {titles:?}");
        assert!(
            held.is_some_and(|title| title.contains(cause)),
            "{boot}: {titles:?}"
        );
    }
    // A literal service worker is a loaded file; a div is no script.
    let boot = "navigator.serviceWorker.register('/sw.js');\ndocument.createElement('div');\n\
                document.createElement(tag);\n";
    let titles = withheld(&[("web/boot.js", boot), ("web/sw.js", WRITES_OPEN)], true);
    assert!(
        holds(&titles, "open"),
        "the service worker is read: {titles:?}"
    );
    assert!(
        titles
            .iter()
            .all(|title| !title.contains("no native proof")),
        "{titles:?}"
    );
}

/// The titles that hold a global when the page of the entry is `page` and `boot.js` is not loaded.
fn page_withheld(page: &str, outside: &[(&str, &str)]) -> Vec<String> {
    let mut files = vec![
        ("tsconfig.json", "{}"),
        ("src/a.ts", A),
        ("web/index.html", page),
    ];
    files.extend_from_slice(outside);
    let tree = Tree::new(&files);
    let mut request = request(&tree, true);
    request.resolver.browser = Some(BrowserSettings {
        entry: "web/index.html".to_owned(),
        assets: vec!["web".to_owned()],
    });
    collect(&request, provenance())
        .gaps
        .iter()
        .filter(|gap| gap.title.starts_with("Script global "))
        .map(|gap| gap.title.clone())
        .collect()
}

#[test]
fn code_inside_the_page_names_files_like_a_script_does() {
    // Each form loads `/w.js`, which replaces `open`. A form that the closure did not read would
    // drop the file and its gap: a false native proof.
    for page in [
        "<script type=module>import '/w.js';</script>",
        "<script>import('/w.js');</script>",
        "<button onclick=\"import('/w.js')\">go</button>",
        "<a href=\"javascript:import('/w.js')\">go</a>",
        "<script data-note=\">\" src=\"/w.js\"></script>",
        "<script data-note='>' src=/w.js></script>",
        "x < y <script src=/w.js></script>",
        "<!-- <script src=/no.js></script> --><script src=/w.js></script>",
        "<style>a > b {}</style><script src=/w.js></script>",
        "<iframe src=/w.js></iframe>",
        "<frame src=/w.js>",
        "<embed src=/w.js>",
        "<object data=/w.js></object>",
        "<script>CSS.paintWorklet.addModule('/w.js');</script>",
    ] {
        let titles = page_withheld(page, &[("web/w.js", WRITES_OPEN)]);
        assert!(holds(&titles, "open"), "{page}: {titles:?}");
    }
}

#[test]
fn a_page_form_that_cannot_be_followed_holds_every_global() {
    for (page, cause) in [
        (
            "<iframe srcdoc='<script src=/w.js></script>'></iframe>",
            "srcdoc",
        ),
        (
            "<script>import(path);</script>",
            "dynamic import with no literal path",
        ),
        (
            "<button onclick=\"import(x)\">go</button>",
            "dynamic import with no literal path",
        ),
        (
            "<script>CSS.paintWorklet.addModule(path);</script>",
            "worklet module path",
        ),
        ("<script>import(</script>", "cannot be parsed"),
    ] {
        let titles = page_withheld(page, &[]);
        let held = titles
            .iter()
            .find(|title| title.starts_with("Script global Math has no native proof"));
        assert!(
            held.is_some_and(|title| title.contains(cause)),
            "{page}: {titles:?}"
        );
    }
}

// The class of the closure that drops nothing (Codex, round 2): a file has the kind of its loading
// context and not of its name, a character reference is decoded before an attribute is read, and
// a visit is keyed by the file and the URL.
const IMPORTS_W: &str = "import('/w.js');\n";

#[test]
fn a_script_context_makes_a_file_code_whatever_its_name_says() {
    for name in ["boot.JS", "boot.Js", "boot.txt", "boot.mjs", "boot"] {
        let page = format!("<script src=/{name}></script>");
        let titles = page_withheld(
            &page,
            &[
                (&format!("web/{name}"), IMPORTS_W),
                ("web/w.js", WRITES_OPEN),
            ],
        );
        assert!(
            holds(&titles, "open"),
            "{name} imports the writer: {titles:?}"
        );
        let titles = page_withheld(&page, &[(&format!("web/{name}"), WRITES_OPEN)]);
        assert!(holds(&titles, "open"), "{name} is the writer: {titles:?}");
    }
    // The same for a module that a module imports and for a worker.
    let page = "<script type=module src=/a.js></script>";
    let outside = [
        ("web/a.js", "import './b.TXT';\nnew Worker('/c.data');\n"),
        ("web/b.TXT", WRITES_OPEN),
        ("web/c.data", "self.close = () => 1;\n"),
    ];
    let titles = page_withheld(page, &outside);
    assert!(
        holds(&titles, "open") && holds(&titles, "close"),
        "{titles:?}"
    );
}

#[test]
fn a_page_context_reads_a_document_by_its_kind_and_holds_what_it_does_not_read() {
    let writer = [("web/w.js", WRITES_OPEN)];
    let inner = "<script src=/w.js></script>";
    for name in ["x.html", "x.HTML", "x.htm"] {
        let page = format!("<iframe src=/{name}></iframe>");
        let titles = page_withheld(&page, &[(&format!("web/{name}"), inner), writer[0]]);
        assert!(holds(&titles, "open"), "{name}: {titles:?}");
    }
    let titles = page_withheld("<iframe src=/x.png></iframe>", &[("web/x.png", "not code")]);
    assert!(titles.is_empty(), "a picture holds no code: {titles:?}");
    for name in ["x.svg", "x.bin", "x"] {
        let page = format!("<object data=/{name}></object>");
        let titles = page_withheld(&page, &[(&format!("web/{name}"), "<svg/>")]);
        let held = titles
            .iter()
            .find(|title| title.contains("document that is not read"));
        assert!(
            held.is_some(),
            "{name} is a document that the reader does not read: {titles:?}"
        );
    }
}

#[test]
fn a_character_reference_is_decoded_before_an_attribute_is_read() {
    // Each page loads `/w.js` once the browser has decoded it.
    for page in [
        "<script type=\"mod&#117;le\">import '/w.js';</script>",
        "<script type=\"mod&#x75;le\">import '/w.js';</script>",
        "<script type=\" TEXT/JavaScript ; charset=x \">import('/w.js');</script>",
        "<script src=\"/w&#46;js\"></script>",
        "<script src=\"&#x2f;w.js\"></script>",
        "<script src=\"&sol;w&period;js\"></script>",
        "<script src=\" /w.js \n\"></script>",
        "<script src=\"\\w.js\"></script>",
        "<script src=/w%2Ejs></script>",
        "<script src=\"/w.js?a=1&b=2\"></script>",
        "<a href=\"jav&#x09;ascript:import('/w.js')\">go</a>",
        "<a href=\"jav&Tab;ascript&colon;import('/w.js')\">go</a>",
        "<a href=\"  JAVASCRIPT:import('/w.js')\">go</a>",
        "<button onclick=\"import(&#39;/w.js&#39;)\">go</button>",
        "<link rel=\"preload modulepreload\" href=/w.js>",
    ] {
        let titles = page_withheld(page, &[("web/w.js", WRITES_OPEN)]);
        assert!(holds(&titles, "open"), "{page}: {titles:?}");
    }
    // A named reference that the reader does not know can spell anything: the run is held.
    for page in [
        "<script src=\"/w&bogus;js\"></script>",
        "<script type=\"&bogus;\">import '/w.js';</script>",
    ] {
        let titles = page_withheld(page, &[("web/w.js", WRITES_OPEN)]);
        let held = titles
            .iter()
            .find(|title| title.starts_with("Script global Math has no native proof"));
        assert!(
            held.is_some_and(|title| title.contains("character reference")),
            "{page}: {titles:?}"
        );
    }
    let titles = page_withheld("<script src=%ZZ></script>", &[]);
    assert!(
        titles.iter().any(|title| title.contains("percent escape")),
        "{titles:?}"
    );
}

#[test]
fn one_file_served_at_two_urls_is_read_at_both() {
    // `/shared/boot.js` and `/boot.js` are the same file, but `./writer.js` is not the same path.
    let page = "<script type=module src=/shared/boot.js></script>\
                <script type=module src=/boot.js></script>";
    let outside = [
        ("web/shared/boot.js", "import './writer.js';\n"),
        ("web/shared/writer.js", WRITES_OPEN),
        ("web/writer.js", WRITES_CLOSE),
    ];
    let mut files = vec![
        ("tsconfig.json", "{}"),
        ("src/a.ts", A),
        ("web/index.html", page),
    ];
    files.extend_from_slice(&outside);
    let tree = Tree::new(&files);
    let mut request = request(&tree, true);
    request.resolver.browser = Some(BrowserSettings {
        entry: "web/index.html".to_owned(),
        assets: vec!["web".to_owned(), "web/shared".to_owned()],
    });
    let titles: Vec<String> = collect(&request, provenance())
        .gaps
        .iter()
        .filter(|gap| gap.title.starts_with("Script global "))
        .map(|gap| gap.title.clone())
        .collect();
    assert!(
        holds(&titles, "open"),
        "/shared/boot.js reaches /shared/writer.js: {titles:?}"
    );
    assert!(
        holds(&titles, "close"),
        "/boot.js reaches /writer.js: {titles:?}"
    );
}
