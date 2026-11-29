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
        ("import 'lodash';\n", "bare module specifier"),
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
    let found = super::page_references("p.html", page.as_bytes());
    let paths: Vec<&str> = found
        .found
        .iter()
        .map(|(path, _, _)| path.as_str())
        .collect();
    assert_eq!(paths, ["/yes.js", "/pre.js", "/frame.html"]);
    // The inline script at the end is code that the reader does not follow.
    assert!(found
        .incomplete
        .is_some_and(|cause| cause.contains("inline script")));
}

#[test]
fn a_base_element_and_an_import_map_hold_every_global_because_they_change_what_a_path_means() {
    for page in [
        "<base href=/other/><script src=/boot.js></script>",
        "<script type=importmap>{\"imports\":{}}</script><script src=/boot.js></script>",
    ] {
        let found = super::page_references("p.html", page.as_bytes());
        assert!(found.incomplete.is_some(), "{page}");
    }
}

#[test]
fn code_that_makes_a_script_or_registers_a_worker_is_followed_or_holds_every_global() {
    // A script that a loaded file creates can load any file: the scope never narrows past it.
    for (boot, cause) in [
        (
            "document.createElement('script').src = '/x.js';\n",
            "write of a member that loads",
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
    let boot = "navigator.serviceWorker.register('/sw.js');\ndocument.createElement('div');\n";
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
fn markup_that_names_a_file_is_read_as_a_browser_reads_it() {
    // Each page loads `/w.js`, which replaces `open`. A form that the closure did not read would
    // drop the file and its gap: a false native proof.
    for page in [
        "<script data-note=\">\" src=\"/w.js\"></script>",
        "<script data-note='>' src=/w.js></script>",
        "x < y <script src=/w.js></script>",
        "<!-- <script src=/no.js></script> --><script src=/w.js></script>",
        "<style>a > b {}</style><script src=/w.js></script>",
        "<iframe src=/w.js></iframe>",
        "<frame src=/w.js>",
        "<embed src=/w.js>",
        "<object data=/w.js></object>",
    ] {
        let titles = page_withheld(page, &[("web/w.js", WRITES_OPEN)]);
        assert!(holds(&titles, "open"), "{page}: {titles:?}");
    }
}

#[test]
fn a_page_form_that_the_reader_does_not_read_holds_every_global() {
    // The reader does not parse code in a page: a browser and the reader could read it differently.
    for (page, cause) in [
        (
            "<iframe srcdoc='<script src=/w.js></script>'></iframe>",
            "srcdoc",
        ),
        ("<script>import('/w.js');</script>", "inline script"),
        (
            "<script type=module>import '/w.js';</script>",
            "inline script",
        ),
        (
            "<script type=\"mod&#117;le\">import '/w.js';</script>",
            "inline script",
        ),
        (
            "<script>// </script-not>\nimport('/w.js')</script>",
            "inline script",
        ),
        (
            "<script>x</script-not><script src=/w.js></script>",
            "inline script",
        ),
        (
            "<button onclick=\"import('/w.js')\">go</button>",
            "event handler",
        ),
        (
            "<button onclick=\"import(&#39;/w.js&#39;)\">go</button>",
            "event handler",
        ),
        (
            "<a href=\"javascript:import('/w.js')\">go</a>",
            "javascript: address",
        ),
        (
            "<a href=\"jav&#x09;ascript:import('/w.js')\">go</a>",
            "javascript: address",
        ),
        (
            "<a href=\"jav&Tab;ascript&colon;import('/w.js')\">go</a>",
            "javascript: address",
        ),
        (
            "<a href=\"  JAVASCRIPT:import('/w.js')\">go</a>",
            "javascript: address",
        ),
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
        "<script src=\"/w&#46;js\"></script>",
        "<script src=\"&#x2f;w.js\"></script>",
        "<script src=\"&sol;w&period;js\"></script>",
        "<script src=\" /w.js \n\"></script>",
        "<script src=\"\\w.js\"></script>",
        "<script src=/w%2Ejs></script>",
        "<script src=\"/w.js?a=1&b=2\"></script>",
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

#[test]
fn a_data_script_holds_nothing() {
    // A script whose type is data is no code, also when a character reference spells the type.
    for page in [
        "<script type=application/json>{\"a\":1}</script>",
        "<script type=\"appl&#105;cation/json\">{\"a\":1}</script>",
        "<script type=\"text/template\"><b>x</b></script>",
    ] {
        let titles = page_withheld(page, &[]);
        assert!(titles.is_empty(), "{page}: {titles:?}");
    }
}

#[test]
fn a_backslash_in_a_path_literal_holds_the_run_because_it_can_spell_another_path() {
    for boot in [
        "import('./\\u0077.js');\n",
        "import('./w\\x2ejs');\n",
        "import(`./\\u0077.js`);\n",
        "new Worker('./\\u0077.js');\n",
        "importScripts('\\u002fw.js');\n",
    ] {
        let titles = page_withheld(PAGE, &[("web/boot.js", boot), ("web/w.js", WRITES_OPEN)]);
        let held = titles
            .iter()
            .find(|title| title.starts_with("Script global Math has no native proof"));
        assert!(
            held.is_some_and(|title| title.contains("no literal")),
            "{boot}: {titles:?}"
        );
    }
}

#[test]
fn the_body_of_a_script_ends_at_the_end_tag_name_followed_by_a_delimiter() {
    let text = "<script>a</script-not>b</SCRIPT >c";
    assert_eq!(
        super::closing_tag(text, 8, "script"),
        text.find("</SCRIPT").unwrap_or(0)
    );
    assert_eq!(super::closing_tag("<script>a</script/>", 8, "script"), 9);
    assert_eq!(super::closing_tag("<script>a</script", 8, "script"), 9);
    assert_eq!(super::closing_tag("<script>a</scriptx", 8, "script"), 18);
}

#[test]
fn only_a_known_data_type_is_no_code_and_every_other_inline_script_holds() {
    // The browser runs each of these (the JavaScript MIME types, and no type); unknown types hold too.
    for kind in [
        "type=application/x-javascript",
        "type=text/jscript",
        "type=text/livescript",
        "type=text/javascript1.2",
        "type=application/x-ecmascript",
        "type=text/x-javascript",
        "type=module",
        "type=\"\"",
        "type=foo/bar",
        "language=javascript",
        "",
    ] {
        let page = format!("<script {kind}>import('/w.js')</script>");
        let titles = page_withheld(&page, &[("web/w.js", WRITES_OPEN)]);
        let held = titles
            .iter()
            .find(|title| title.starts_with("Script global Math has no native proof"));
        assert!(
            held.is_some_and(|title| title.contains("inline script")),
            "{page}: {titles:?}"
        );
    }
}

/// Whether the run is held because a path cannot be read: the cause of the hold, if any.
fn path_hold(page: &str, outside: &[(&str, &str)]) -> Option<String> {
    page_withheld(page, outside)
        .into_iter()
        .find(|title| title.starts_with("Script global Math has no native proof"))
}

#[test]
fn a_url_in_an_attribute_is_relative_to_its_page_with_or_without_a_dot() {
    // `a.js` in `src` is a URL, not a package name: it is `/a.js` for the entry page.
    for page in [
        "<script src=a.js></script>",
        "<script src=./a.js></script>",
        "<script src=\"/a.js\"></script>",
        "<link rel=modulepreload href=a.js>",
        "<link rel=modulepreload href=./a.js>",
    ] {
        let titles = page_withheld(page, &[("web/a.js", WRITES_OPEN)]);
        assert!(
            path_hold(page, &[("web/a.js", WRITES_OPEN)]).is_none(),
            "{page}: {titles:?}"
        );
        assert!(holds(&titles, "open"), "{page}: {titles:?}");
    }
    for page in [
        "<iframe src=f.html></iframe>",
        "<iframe src=./f.html></iframe>",
    ] {
        let outside = [
            ("web/f.html", "<script src=/a.js></script>"),
            ("web/a.js", WRITES_OPEN),
        ];
        let titles = page_withheld(page, &outside);
        assert!(
            holds(&titles, "open") && path_hold(page, &outside).is_none(),
            "{page}: {titles:?}"
        );
    }
    // The page's own folder: `a.js` next to `/sub/p.html` is `/sub/a.js`.
    let outside = [
        ("web/sub/p.html", "<script src=a.js></script>"),
        ("web/sub/a.js", WRITES_OPEN),
        ("web/a.js", WRITES_CLOSE),
    ];
    let titles = page_withheld("<iframe src=sub/p.html></iframe>", &outside);
    assert!(
        holds(&titles, "open") && !holds(&titles, "close"),
        "{titles:?}"
    );
}

#[test]
fn a_module_specifier_that_is_a_bare_name_is_still_held_and_a_relative_one_is_followed() {
    let page = "<script type=module src=/m.js></script>";
    for boot in [
        "import 'a.js';\n",
        "import x from 'a.js';\n",
        "export * from 'a.js';\n",
        "export { y } from 'a.js';\n",
        "import('a.js');\n",
    ] {
        let cause = path_hold(page, &[("web/m.js", boot), ("web/a.js", WRITES_OPEN)]);
        assert!(
            cause.is_some_and(|c| c.contains("bare module specifier")),
            "{boot}"
        );
    }
    for boot in [
        "import './a.js';\n",
        "export * from './a.js';\n",
        "import('./a.js');\n",
        "import '/a.js';\n",
    ] {
        let outside = [("web/m.js", boot), ("web/a.js", WRITES_OPEN)];
        assert!(path_hold(page, &outside).is_none(), "{boot}");
        assert!(holds(&page_withheld(page, &outside), "open"), "{boot}");
    }
}

#[test]
fn new_url_with_import_meta_url_is_relative_to_the_module_with_or_without_a_dot() {
    // `/js/boot.js` loads `new URL(path, import.meta.url)`: the path is relative to `/js/`.
    let page = "<script src=/js/boot.js></script>";
    for url in ["'v.js'", "'./v.js'"] {
        for ctor in ["Worker", "SharedWorker"] {
            let boot = format!("new {ctor}(new URL({url}, import.meta.url));\n");
            let outside = [
                ("web/js/boot.js", boot.as_str()),
                ("web/js/v.js", WRITES_CLOSE),
                ("web/v.js", WRITES_OPEN),
            ];
            let titles = page_withheld(page, &outside);
            assert!(path_hold(page, &outside).is_none(), "{boot}: {titles:?}");
            assert!(
                holds(&titles, "close") && !holds(&titles, "open"),
                "{boot}: {titles:?}"
            );
        }
    }
    // A base that is not `import.meta.url` holds.
    for boot in [
        "new Worker(new URL('v.js', document.baseURI));\n",
        "new Worker(new URL('v.js'));\n",
    ] {
        let cause = path_hold(page, &[("web/js/boot.js", boot)]);
        assert!(cause.is_some_and(|c| c.contains("worker path")), "{boot}");
    }
}

#[test]
fn a_loader_that_resolves_against_the_document_reads_a_name_against_the_page_with_or_without_a_dot()
{
    // `/js/boot.js` is loaded by the entry `/`: `new Worker('w.js')` is `/w.js`, not `/js/w.js`.
    let page = "<script src=/js/boot.js></script>";
    for boot in [
        "new Worker('w.js');\n",
        "new Worker('./w.js');\n",
        "new SharedWorker('w.js');\n",
        "navigator.serviceWorker.register('./w.js');\n",
        "navigator.serviceWorker.register('w.js');\n",
        "CSS.paintWorklet.addModule('w.js');\n",
        "CSS.paintWorklet.addModule('./w.js');\n",
    ] {
        let outside = [
            ("web/js/boot.js", boot),
            ("web/w.js", WRITES_OPEN),
            ("web/js/w.js", WRITES_CLOSE),
        ];
        let titles = page_withheld(page, &outside);
        assert!(path_hold(page, &outside).is_none(), "{boot}: {titles:?}");
        assert!(
            holds(&titles, "open") && !holds(&titles, "close"),
            "{boot}: {titles:?}"
        );
    }
    // The document is the page that loads the script: an iframe at `/sub/` runs the same script.
    let outside = [
        ("web/sub/p.html", "<script src=/js/boot.js></script>"),
        ("web/js/boot.js", "new Worker('w.js');\n"),
        ("web/sub/w.js", WRITES_CLOSE),
    ];
    let titles = page_withheld("<iframe src=/sub/p.html></iframe>", &outside);
    assert!(holds(&titles, "close"), "{titles:?}");
    // A worker is its own document: `/js/main.js` run as a worker reads `new Worker('./child.js')` as
    // `/js/child.js`, not `/child.js`; a service worker too.
    for boot in [
        "new Worker('/js/main.js');\n",
        "navigator.serviceWorker.register('/js/main.js');\n",
    ] {
        let near = [
            ("web/js/boot.js", boot),
            ("web/js/main.js", "new Worker('./child.js');\n"),
            ("web/js/child.js", "export {};\n"),
        ];
        assert!(path_hold(page, &near).is_none(), "{boot}");
        let far = [
            ("web/js/boot.js", boot),
            ("web/js/main.js", "new Worker('./child.js');\n"),
            ("web/child.js", "export {};\n"),
        ];
        let cause = path_hold(page, &far);
        assert!(
            cause.is_some_and(|c| c.contains("in no assets folder")),
            "{boot}"
        );
    }
    // The same through `new URL(…, import.meta.url)`: the child is a worker too.
    let boot = "new Worker(new URL('./main.js', import.meta.url));\n";
    let outside = [
        ("web/js/boot.js", boot),
        ("web/js/main.js", "new Worker('child.js');\n"),
        ("web/js/child.js", "export {};\n"),
    ];
    assert!(path_hold(page, &outside).is_none());
    // A worker script reads `importScripts('x.js')` against its own URL: `/js/x.js`, not `/x.js`.
    let boot = "new Worker('/js/wk.js');\n";
    let wk = "importScripts('x.js');\n";
    let near = [
        ("web/js/boot.js", boot),
        ("web/js/wk.js", wk),
        ("web/js/x.js", "export {};\n"),
    ];
    assert!(path_hold(page, &near).is_none());
    let far = [
        ("web/js/boot.js", boot),
        ("web/js/wk.js", wk),
        ("web/x.js", "export {};\n"),
    ];
    let cause = path_hold(page, &far);
    assert!(cause.is_some_and(|c| c.contains("in no assets folder")));
    // `<base>` still holds.
    let cause = path_hold("<base href=/x/><script src=a.js></script>", &[]);
    assert!(cause.is_some_and(|c| c.contains("base")));
}

#[test]
fn a_loader_that_the_global_object_qualifies_is_read_like_the_bare_one() {
    for boot in [
        "new window.Worker('/w.js');\n",
        "new globalThis.SharedWorker('/w.js');\n",
        "new self.Worker('/w.js');\n",
        "self.importScripts('/w.js');\n",
    ] {
        let titles = page_withheld(PAGE, &[("web/boot.js", boot), ("web/w.js", WRITES_OPEN)]);
        assert!(holds(&titles, "open"), "{boot}: {titles:?}");
    }
}

/// The cause of the hold for a boot script, or `None` when the run is not held.
fn hold_cause(boot: &str) -> Option<String> {
    page_withheld(PAGE, &[("web/boot.js", boot)])
        .into_iter()
        .find(|title| title.starts_with("Script global Math has no native proof"))
}

// The class hold of AD-1460: a loaded script that can create a loading element or write markup can load a
// file that no entry names. The reader never follows it; it holds the run.
#[test]
fn creating_an_element_that_loads_or_whose_tag_the_reader_cannot_read_holds_the_run() {
    for boot in [
        "document.createElement('script');\n",
        "document.createElement('IFRAME');\n",
        "document.createElement('frame');\n",
        "document.createElement('object');\n",
        "document.createElement('embed');\n",
        "document.createElementNS(ns, 'iframe');\n",
        // A tag in a variable is a hold: it can be any of the above.
        "function element(tag) { return document.createElement(tag); }\n",
        "function svg(name) { return document.createElementNS('http://www.w3.org/2000/svg', name); }\n",
        "const f = document.createElement('iframe'); f.src = '/frame.html'; document.body.append(f);\n",
    ] {
        assert!(hold_cause(boot).is_some(), "{boot}");
    }
    for boot in [
        "document.createElement('div');\n",
        "document.createElement('wbr');\n",
        "document.createElementNS('http://www.w3.org/2000/svg', 'path');\n",
        "const make = { p: () => document.createElement('p') };\n",
    ] {
        assert!(hold_cause(boot).is_none(), "{boot}");
    }
}

#[test]
fn writing_markup_holds_the_run_and_reading_it_does_not() {
    for boot in [
        "el.innerHTML = x;\n",
        "el.outerHTML = '<b></b>';\n",
        "frame.srcdoc = x;\n",
        "el['innerHTML'] = x;\n",
        "el.innerHTML += x;\n",
        "el.insertAdjacentHTML('beforeend', x);\n",
        "document.write(x);\n",
        "document.writeln(x);\n",
    ] {
        assert!(hold_cause(boot).is_some(), "{boot}");
    }
    for boot in [
        "const html = el.innerHTML;\n",
        "el.textContent = x;\n",
        "el.append(x);\n",
        "el.setAttribute('class', x);\n",
    ] {
        assert!(hold_cause(boot).is_none(), "{boot}");
    }
}

// The URL-bearing sinks (AD-1460, round 7): a loaded script that writes a member which carries a URL,
// changes `location`, opens a window or sets such an attribute can load a file that no entry names.
fn assert_holds_and_passes(holds: &[&str], passes: &[&str]) {
    for boot in holds {
        assert!(hold_cause(&format!("{boot}\n")).is_some(), "{boot}");
    }
    for boot in passes {
        assert!(hold_cause(&format!("{boot}\n")).is_none(), "{boot}");
    }
}

#[test]
fn writing_a_member_that_carries_a_url_holds_the_run_and_reading_it_does_not() {
    assert_holds_and_passes(
        &[
            "preview.src = '/frame.html';",
            "document.getElementById('preview').src = x;",
            "el.srcdoc = x;",
            "el.data = x;",
            "link.href = x;",
            "form.action = x;",
            "button.formAction = x;",
            "applet.codebase = x;",
            "el['src'] = x;",
            "el.href += x;",
            "el.SRC = x;",
        ],
        &[
            "el.className = x;",
            "el.title = x;",
            "const s = el.src; const h = a.href;",
            "el.dataset.theme = x;",
        ],
    );
}

#[test]
fn changing_location_or_opening_a_window_holds_the_run_and_reading_location_does_not() {
    assert_holds_and_passes(
        &[
            "location = x;",
            "location.href = x;",
            "window.location.hash = x;",
            "document.location = x;",
            "location['href'] = x;",
            "location.assign(x);",
            "window.location.replace(x);",
            "window.open(x);",
            "open(x);",
            "self.open(x);",
            "globalThis.open(x);",
        ],
        &[
            "const h = location.href;",
            "history.replaceState(null, '', u);",
            "xhr.open('GET', u);",
            "list.assign(x);",
            "text.replace(a, b);",
            "new URL(location.href);",
        ],
    );
}

#[test]
fn setting_an_attribute_that_loads_or_whose_name_is_no_literal_holds_the_run() {
    assert_holds_and_passes(
        &[
            "el.setAttribute('src', x);",
            "el.setAttribute('SRCDOC', x);",
            "el.setAttribute('data', x);",
            "el.setAttribute('href', x);",
            "el.setAttribute('action', x);",
            "el.setAttribute('formaction', x);",
            "el.setAttributeNS(null, 'href', x);",
            // A name in a variable can be any of them.
            "el.setAttribute(name, x);",
            "el.setAttributeNS(ns, name, x);",
        ],
        &[
            "el.setAttribute('class', x);",
            "el.setAttribute('aria-hidden', 'true');",
            "el.setAttributeNS(null, 'viewBox', v);",
        ],
    );
}

#[test]
fn an_entry_that_is_not_at_the_top_of_an_assets_folder_holds_the_run() {
    // `web/pages/index.html` is served at `/pages/index.html` with assets `web`: `./boot.js` is
    // `web/pages/boot.js`, not `web/boot.js`. The reader does not derive that URL: it holds.
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", A),
        ("web/pages/index.html", "<script src=./boot.js></script>"),
        ("web/boot.js", "export {};\n"),
        ("web/pages/boot.js", WRITES_OPEN),
    ]);
    let mut request = request(&tree, true);
    request.resolver.browser = Some(BrowserSettings {
        entry: "web/pages/index.html".to_owned(),
        assets: vec!["web".to_owned()],
    });
    let titles: Vec<String> = collect(&request, provenance())
        .gaps
        .iter()
        .filter(|gap| gap.title.starts_with("Script global "))
        .map(|gap| gap.title.clone())
        .collect();
    assert!(
        titles
            .iter()
            .any(|t| t.contains("not at the top of an assets folder")),
        "{titles:?}"
    );
    // The same page with its own folder as the assets folder is at the top and is read.
    request.resolver.browser = Some(BrowserSettings {
        entry: "web/pages/index.html".to_owned(),
        assets: vec!["web/pages".to_owned()],
    });
    let titles: Vec<String> = collect(&request, provenance())
        .gaps
        .iter()
        .map(|gap| gap.title.clone())
        .collect();
    assert!(
        titles.iter().any(|t| t.starts_with("Script global open ")),
        "{titles:?}"
    );
    assert!(
        !titles.iter().any(|t| t.contains("not at the top")),
        "{titles:?}"
    );
}

#[test]
fn a_page_with_a_bom_that_is_not_utf8_or_a_nul_byte_holds_the_run() {
    let utf16: Vec<u8> = [
        &[0xFF_u8, 0xFE][..],
        &"<script src=/w.js></script>"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>(),
    ]
    .concat();
    let utf16_be: Vec<u8> = [0xFE_u8, 0xFF, 0, b'<'].to_vec();
    let nul = b"<script src=/w.js></script>\0".to_vec();
    for bytes in [utf16, utf16_be, nul] {
        let found = super::page_references("p.html", &bytes);
        assert!(
            found.incomplete.is_some_and(|c| c.contains("encoding")),
            "{bytes:?}"
        );
    }
    // A UTF-8 BOM is read as UTF-8.
    let mut bom = vec![0xEF_u8, 0xBB, 0xBF];
    bom.extend_from_slice(b"<script src=/w.js></script>");
    let found = super::page_references("p.html", &bom);
    assert!(found.incomplete.is_none() && found.found.len() == 1);
}
