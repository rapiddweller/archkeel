// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the proof that a global of the scan is the native one (#1546). `src/a.ts` calls
// `window.open()` and `Math.max()`. A file of the repository outside the scan root `src` replaces
// a global: in a browser that loads it, `a` then calls code that the scan does not see. The guard
// must withhold the proof of that global and name the file and the line; other globals keep their
// proof. A test file, a declaration, an installed package and a hidden directory are not read.

use archkeel_snapshot::test_tree::Tree;

use crate::collect::collect;
use crate::collect::tests::{provenance, request};

const A: &str = "window.open();\nexport const m = Math.max(1, 2);\n";
const B: &str = "export function hidden() {}\n";

#[test]
fn outside_writer_has_one_window_for_two_readers() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        (
            "src/a.ts",
            "document.querySelector('a');\ndocument.querySelector('b');\nMath.max(1, 2);\n",
        ),
        ("boot.js", "document.querySelector = other;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    let windows: Vec<_> = facts
        .gaps
        .iter()
        .filter(|gap| gap.title.contains("Script global document is patched"))
        .collect();
    assert_eq!(windows.len(), 1);
    let cited: Vec<_> = windows[0]
        .evidence_ids
        .iter()
        .filter_map(|id| facts.evidence.iter().find(|e| &e.id == id))
        .map(|e| e.file.as_str())
        .collect();
    assert_eq!(cited.first(), Some(&"boot.js"));
    assert_eq!(cited.iter().filter(|file| **file == "src/a.ts").count(), 2);
    assert!(facts.imports.iter().any(|target| matches!(
        target,
        archkeel_facts::envelope::Target::Builtin { name, .. } if name == "document"
    )));
    assert!(!facts
        .gaps
        .iter()
        .any(|gap| gap.title.contains("Script global Math")));
}

#[test]
fn one_global_with_two_outside_writers_has_one_window_that_lists_both() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "document.querySelector('a');\n"),
        ("one.js", "document.querySelector = first;\n"),
        ("two.js", "document.querySelector = second;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    let windows: Vec<_> = facts
        .gaps
        .iter()
        .filter(|gap| gap.data.data().attribute.as_deref() == Some("document"))
        .collect();
    assert_eq!(windows.len(), 1);
    let mut cited: Vec<_> = windows[0]
        .evidence_ids
        .iter()
        .filter_map(|id| facts.evidence.iter().find(|e| &e.id == id))
        .map(|e| e.file.as_str())
        .collect();
    cited.sort();
    assert_eq!(cited, ["one.js", "src/a.ts", "two.js"]);
}

#[test]
fn two_globals_of_one_writer_have_two_windows() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        (
            "src/a.ts",
            "document.querySelector('a'); location.reload();\n",
        ),
        (
            "boot.js",
            "document.querySelector = first; location.reload = second;\n",
        ),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    let mut globals: Vec<_> = facts
        .gaps
        .iter()
        .filter_map(|gap| gap.data.data().attribute.as_deref())
        .collect();
    globals.sort();
    assert_eq!(globals, ["document", "location"]);
}

#[test]
fn a_computed_outside_write_keeps_the_written_global_slot() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "document.querySelector('a');\n"),
        ("boot.js", "window[choice] = replacement;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert!(facts.imports.iter().any(|target| matches!(
        target,
        archkeel_facts::envelope::Target::Builtin { name, .. } if name == "document"
    )));
}

/// The gaps of the project that withhold a global for a file outside the scan roots, with the
/// global and the cited places.
fn withheld(outside: &[(&str, &str)]) -> Vec<String> {
    let mut files = vec![("tsconfig.json", "{}"), ("src/a.ts", A), ("src/b.ts", B)];
    files.extend_from_slice(outside);
    let tree = Tree::new(&files);
    let facts = collect(&request(&tree, true), provenance());
    facts
        .gaps
        .iter()
        .filter(|gap| {
            gap.title
                .contains("replaced by a file outside the scan roots")
        })
        .map(|gap| gap.title.clone())
        .collect()
}

fn holds(outside: &[(&str, &str)], name: &str) -> bool {
    withheld(outside)
        .iter()
        .any(|title| title.starts_with(&format!("Script global {name} ")))
}

#[test]
fn the_plant_of_1546_withholds_open() {
    let boot = "import { hidden } from './src/b';\nwindow.open = hidden as any;\n";
    assert!(holds(&[("boot.ts", boot)], "open"));
    assert!(!holds(&[("boot.ts", boot)], "Math"), "Math keeps its proof");
    assert!(withheld(&[]).is_empty(), "no outside file, no gap");
}

#[test]
fn each_form_that_replaces_a_global_withholds_it() {
    let forms = [
        ("globalThis.open = () => 1;", "open"),
        ("self['open'] = () => 1;", "open"),
        ("window.self.open = () => 1;", "open"),
        ("open = () => 1;", "open"),
        (
            "Object.defineProperty(window, 'open', { value: 1 });",
            "open",
        ),
        ("Object.assign(window, { open: 1 });", "open"),
        ("Reflect.set(globalThis, 'open', 1);", "open"),
        ("window.__defineGetter__('open', () => 1);", "open"),
        ("function open() {}", "open"),
        ("var open = 1;", "open"),
    ];
    for (code, name) in forms {
        assert!(holds(&[("boot.js", code)], name), "{code}");
    }
    for rel in [
        ".storybook/preview.js",
        ".vitepress/theme/index.ts",
        ".config/boot.js",
    ] {
        assert!(
            holds(&[(rel, "window.open = () => 1;\n")], "open"),
            "a hidden folder: {rel}"
        );
    }
    let page = "<html><body>\n<script>\nwindow.open = () => 1;\n</script></body></html>\n";
    assert!(holds(&[("index.html", page)], "open"), "an inline script");
}

#[test]
fn a_write_whose_name_the_guard_cannot_read_withholds_every_global() {
    let code = "const k = ['op', 'en'].join('');\nwindow[k] = () => 1;\n";
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("src/a.ts", A), ("boot.js", code)]);
    let facts = collect(&request(&tree, true), provenance());
    let windows: Vec<_> = facts
        .gaps
        .iter()
        .filter(|gap| gap.data.data().file.as_deref() == Some("boot.js"))
        .collect();
    let lines: Vec<_> = windows
        .iter()
        .flat_map(|gap| gap.evidence_ids.iter())
        .filter_map(|id| facts.evidence.iter().find(|e| &e.id == id))
        .filter(|e| e.file == "src/a.ts")
        .map(|e| e.line)
        .collect();
    assert!(lines.contains(&1));
    assert!(lines.contains(&2));
}

#[test]
fn a_file_that_replaces_no_global_keeps_the_proof() {
    let quiet = [
        (
            "vite.config.ts",
            "import { x } from 'vite';\nexport default { x };\n",
        ),
        (
            "tools/env.js",
            "process.env.NODE_ENV = 'production';\ndocument.title = 'x';\n",
        ),
        (
            "tools/local.js",
            "let open = 1;\nfunction f() { open = 2; }\nexport { f };\n",
        ),
        (
            "page.html",
            "<script src=\"app.js\"></script>\n<script type=\"text/template\">open = 1</script>\n",
        ),
        (
            "module.html",
            "<script type=\"module\">\nconst open = 1;\n</script>\n",
        ),
    ];
    for (rel, code) in quiet {
        assert!(
            withheld(&[(rel, code)]).is_empty(),
            "{rel}: {:?}",
            withheld(&[(rel, code)])
        );
    }
}

#[test]
fn an_outside_local_receiver_keeps_the_window() {
    let source = "export function open() {}\nconst m = { open: 1 };\nm.open = 2;\n";
    let outside = [("tools/build.mjs", source)];
    assert!(holds(&outside, "open"));
    assert!(!holds(&outside, "Math"));
}

#[test]
fn a_test_file_a_declaration_and_an_installed_package_are_not_read() {
    let write = "window.open = () => 1;\n";
    for rel in [
        "tests/setup.ts",
        "boot.test.ts",
        "types/global.d.ts",
        "node_modules/lib/index.js",
        ".git/hooks/pre-commit.js",
        ".venv/lib/site/static/app.js",
    ] {
        assert!(withheld(&[(rel, write)]).is_empty(), "{rel}");
    }
}

#[test]
fn the_gap_cites_the_write() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", A),
        ("src/b.ts", B),
        (
            "boot.ts",
            "import { hidden } from './src/b';\nwindow.open = hidden as any;\n",
        ),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    let gap = facts
        .gaps
        .iter()
        .find(|gap| gap.title.starts_with("Script global open is replaced"))
        .expect("a gap for open");
    let cited: Vec<String> = gap
        .evidence_ids
        .iter()
        .filter_map(|id| facts.evidence.iter().find(|e| &e.id == id))
        .map(|e| format!("{}:{}", e.file, e.line))
        .collect();
    assert!(cited.contains(&"boot.ts:2".to_owned()), "{cited:?}");
    assert!(cited.iter().any(|at| at.starts_with("src/a.ts:")));
}

#[test]
fn a_file_that_the_guard_cannot_read_withholds_every_global_and_names_the_cause() {
    let big = format!("// {}\n", "x".repeat(4 * 1024 * 1024 + 16));
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", A),
        ("src/b.ts", B),
        ("tools/big.js", big.as_str()),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    let causes: Vec<&str> = facts
        .gaps
        .iter()
        .map(|gap| gap.title.as_str())
        .filter(|title| title.contains("the global-writer guard cannot read tools/big.js"))
        .collect();
    assert!(
        causes
            .iter()
            .any(|t| t.starts_with("Script global open has no native proof")),
        "{causes:?}"
    );
    assert!(
        causes
            .iter()
            .any(|t| t.starts_with("Script global Math has no native proof")),
        "{causes:?}"
    );
}

/// The plants of audit 2 (#1712): each one replaces `window.open` when `boot.ts` runs (tsc 5.9.3
/// accepts each form). The guard reads the file with the write detector of the scan.
const AUDIT: [(&str, &str); 12] = [
    ("alias", "const w: any = window;\nw.open = hidden;"),
    (
        "parameter-alias",
        "function install(w: any) { w.open = hidden; }\ninstall(window);",
    ),
    (
        "object-destructuring",
        "({ open: (window as any).open } = { open: hidden });",
    ),
    ("array-destructuring", "[(window as any).open] = [hidden];"),
    ("for-of-target", "for ((window as any).open of [hidden]) {}"),
    (
        "reflect-apply",
        "Reflect.apply(Reflect.set, null, [window, 'open', hidden]);",
    ),
    (
        "assign-on-alias",
        "const g: any = globalThis;\nObject.assign(g, { open: hidden });",
    ),
    (
        "eval-text",
        "eval(\"window.open = (globalThis as any).h\");",
    ),
    ("function-text", "new Function('h', 'window.open = h');"),
    (
        "default-view",
        "(document.defaultView as any).open = hidden;",
    ),
    ("hidden-folder", "window.open = hidden as any;"),
    ("control", "window.open = hidden as any;"),
];

#[test]
fn each_write_form_of_audit_2_withholds_open() {
    let open: Vec<&str> = AUDIT
        .iter()
        .filter(|(name, code)| {
            let rel = if *name == "hidden-folder" {
                ".vitepress/theme/index.ts"
            } else {
                "boot.ts"
            };
            let text = format!("import {{ hidden }} from './src/b';\n{code}\n");
            !holds(&[(rel, text.as_str())], "open")
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(open.is_empty(), "no gap for: {open:?}");
}
