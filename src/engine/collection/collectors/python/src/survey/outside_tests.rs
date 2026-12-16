// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: a route through a module that code of the repository outside the scan writes is never
// proven (#1522, AD-770). The survey names such a module as an escaped one, as it names a module
// that a module of the scan writes (AD-504).

use archkeel_facts::GapFact;
use archkeel_snapshot::{test_tree::Tree, MAX_FILE_BYTES};

use crate::survey::targets::tests::{surveyed, surveyed_at};

/// The escaped modules, with the files outside the scan roots `outside`.
fn escaped(outside: &[(&str, &str)]) -> Vec<String> {
    let mut files = vec![
        ("src/app/__init__.py", ""),
        ("src/app/lib/__init__.py", "from app.lib.pub import f\n"),
        ("src/app/lib/pub.py", "def f(): return 1\n"),
        ("src/app/lib/_priv.py", "def secret(): return 2\n"),
        ("src/app/consumer.py", "from app.lib import f\n"),
    ];
    files.extend_from_slice(outside);
    let mut names: Vec<String> = surveyed(&files).opaque_surface.into_iter().collect();
    names.sort();
    names
}

const WRITE: &str = "from app.lib._priv import secret\nimport app.lib\napp.lib.f = secret\n";

const HOOK: &str = "import app.lib\napp.lib.__dict__['f'] = None\n";
const SETATTR: &str = "from app import lib\nsetattr(lib, 'f', None)\n";
const READ: &str = "import app.lib\nprint(app.lib.f())\nfrom app.lib import f\nf()\n";
const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n";

#[test]
fn a_script_outside_the_roots_that_writes_a_module_escapes_it() {
    for (rel, text) in [
        ("outside.py", WRITE),
        ("scripts/patch.py", SETATTR),
        ("tools/run.pyw", "import app.lib as m\nm.f = None\n"),
        ("bin/hook.py", HOOK),
    ] {
        let found = escaped(&[(rel, text)]);
        assert!(found.contains(&"app.lib".to_owned()), "{rel}: {text}");
    }
}

#[test]
fn an_outside_writer_uses_the_normalized_import_binding() {
    let found = surveyed(&[
        ("src/app/lib.py", "f = 1\n"),
        ("tools/patch.py", "import ａｐｐ.lib as mod\nmod.f = 2\n"),
    ]);
    assert!(found.opaque_surface.contains("app.lib"));
    assert!(found.unknowns.iter().any(|gap| {
        let data = gap.payload().data();
        data.file.as_deref() == Some("tools/patch.py") && data.runtime_hazard
    }));
}

#[test]
fn a_literal_import_call_in_a_script_escapes_its_target() {
    let text = "import importlib\nimportlib.import_module('app.lib').f = None\n";
    assert!(escaped(&[("outside.py", text)]).contains(&"app.lib".to_owned()));
}

#[test]
fn code_that_writes_no_module_of_the_scan_changes_nothing() {
    let base = escaped(&[]);
    let cases: [&[(&str, &str)]; 10] = [
        // A read, a call and a named import are no write (AD-504).
        &[("outside.py", READ)],
        &[("outside.py", "from app.lib.pub import f\nf()\n")],
        // A test file is under the stated premise of the run, not read.
        &[("tests/test_patch.py", WRITE)],
        &[("patch_test.py", WRITE)],
        // Build output and installed packages are not read.
        &[("build/CACHEDIR.TAG", TAG), ("build/lib/patch.py", WRITE)],
        &[
            (".venv/pyvenv.cfg", "home = /usr\n"),
            (".venv/lib/patch.py", WRITE),
        ],
        // A file that Python cannot run writes nothing.
        &[("broken.py", "import app.lib\napp.lib.f = = 1\n")],
        // A trojan horse whose name cannot name a module of the scan, and inert literal code.
        &[(
            "tools/load.py",
            "import importlib\nimportlib.import_module(f'tools.{x}')\n",
        )],
        &[(
            "tools/pick.py",
            "import importlib\nimportlib.import_module('a' if c else 'b')\n",
        )],
        &[("tools/calc.py", "eval('1 + 1')\nexec('pass')\n")],
    ];
    for files in cases {
        assert_eq!(escaped(files), base, "{files:?}");
    }
}

const SPEC: &str = "import importlib.util\n\
    spec = importlib.util.spec_from_file_location({name}, 'other.py')\n\
    mod = importlib.util.module_from_spec(spec)\nspec.loader.exec_module(mod)\n";

fn loader(name: &str) -> String {
    SPEC.replace("{name}", name)
}

#[test]
fn a_loader_under_a_foreign_literal_name_writes_no_module_of_the_scan() {
    let base = escaped(&[]);
    let cases = [
        // The text that names the package is a string, not a name of a module of the object.
        format!(
            "PACKAGE = 'app'\nTOP = 'app.lib'\n{}",
            loader("'smoke_selection'")
        ),
        loader("name='smoke_selection'").replace("'other.py')", "'o.py')"),
        "from importlib.util import module_from_spec, spec_from_file_location\n\
         PACKAGE = 'app.lib'\nspec = spec_from_file_location('smoke', 'o.py')\n\
         module_from_spec(spec).run()\n"
            .to_owned(),
        "import importlib.util as u\nPACKAGE = 'app'\n\
         spec = u.spec_from_file_location('smoke', 'o.py')\nmod = u.module_from_spec(spec)\n\
         spec.loader.exec_module(mod)\nmod.SMOKE = 1\n"
            .to_owned(),
    ];
    for text in cases {
        assert_eq!(escaped(&[("script/select.py", &text)]), base, "{text}");
    }
}

#[test]
fn a_loader_that_can_name_a_module_of_the_scan_escapes_it() {
    let text = loader("'smoke'") + "import app.lib\nspec.loader.exec_module(app.lib)\n";
    let found = escaped(&[("script/select.py", &text)]);
    assert!(found.contains(&"app.lib".to_owned()), "{text}: {found:?}");
}

#[test]
fn import_state_in_an_outside_file_is_a_reach_gap() {
    for text in [
        "import sys\nsys.modules['app.lib'] = other\n",
        "import sys as state\nstate.modules[name] = other\n",
        "from sys import modules\nmodules['app.lib'] = other\n",
    ] {
        let found = surveyed(&[("src/app/lib.py", ""), ("tools/run.py", text)]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.file.as_deref() == Some("tools/run.py")
                    && !data.runtime_hazard
                    && data.window_inventory_incomplete
                    && gap.title.contains("whole-scope hold")
                    && !gap.title.contains("names ")
                    && matches!(
                        data.effect,
                        Some(archkeel_facts::data::GapEffect::Edges { .. })
                    )
            }),
            "{text}"
        );
    }
}

#[test]
fn each_unread_outside_python_file_has_a_coverage_gap() {
    let tree = Tree::new(&[
        ("src/app/lib.py", ""),
        ("tools/large.py", ""),
        ("tools/bytes.py", ""),
        ("tools/encoding.py", "# coding: latin-1\n"),
        ("tools/syntax.py", "def broken(\n"),
    ]);
    let outside = std::path::Path::new(&tree.path()).join("tools");
    std::fs::OpenOptions::new()
        .write(true)
        .open(outside.join("large.py"))
        .unwrap()
        .set_len(MAX_FILE_BYTES + 1)
        .unwrap();
    std::fs::write(outside.join("bytes.py"), b"\xff").unwrap();

    let found = surveyed_at(&tree);
    for (file, message) in [
        ("tools/large.py", "size limit"),
        ("tools/bytes.py", "decode"),
        ("tools/encoding.py", "latin-1"),
        ("tools/syntax.py", "parse"),
    ] {
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                matches!(gap.payload(), GapFact::CollectionGap(_))
                    && data.file.as_deref() == Some(file)
                    && data
                        .reason
                        .as_ref()
                        .is_some_and(|text| text.contains(message))
                    && !data.runtime_hazard
            }),
            "{file}: {:?}",
            crate::survey::targets::tests::reasons(&found)
        );
    }
    assert!(!found.coverage.full_scope);
}

#[test]
fn scan_exclude_prevents_outside_hold_while_non_excluded_script_still_holds() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib.py", "def run() -> int:\n    return 1\n"),
        (
            "tests_ce/conftest.py",
            "import sys\nsys.path.insert(0, '.')\n",
        ),
        (
            "scripts/bootstrap.py",
            "import sys\nsys.path.insert(0, '.')\n",
        ),
    ]);
    let raw = serde_json::json!({
        "protocol_version": "10.0.0",
        "snapshot": {"root": tree.path(), "git_head": "a".repeat(40), "dirty": false},
        "scope": {"roots": ["src"], "namespace": "app", "exclude_test_sources": false},
        "resolver": {"language": "python", "phase": "imports", "interpreter": {
            "version": "3.14.0", "stdlib_module_names": ["importlib", "json", "os", "sys"],
            "builtin_module_names": []}},
    });
    let request = archkeel_wire::request::decode_python(raw.to_string().as_bytes()).unwrap();

    // Without `scan.exclude`, `tests_ce/conftest.py` (no blanket `tests_*` heuristic) triggers a hold.
    let mut prepared_plain = crate::requirement::Prepared::of(&request).unwrap();
    prepared_plain.excluded = vec!["scripts".to_owned()];
    let plain_survey = crate::survey::survey(&prepared_plain).unwrap();
    assert!(
        plain_survey
            .unknowns
            .iter()
            .any(|gap| gap.payload().data().file.as_deref() == Some("tests_ce/conftest.py")),
        "expected tests_ce/conftest.py hold without tests_ce exclusion"
    );

    // With `scan.exclude = ["tests_ce"]`, `tests_ce/conftest.py` is skipped, while non-excluded
    // `scripts/bootstrap.py` still emits an honest whole-scope hold.
    let mut prepared_excluded = crate::requirement::Prepared::of(&request).unwrap();
    prepared_excluded.excluded = vec!["tests_ce".to_owned()];
    let excluded_survey = crate::survey::survey(&prepared_excluded).unwrap();
    assert!(
        !excluded_survey
            .unknowns
            .iter()
            .any(|gap| gap.payload().data().file.as_deref() == Some("tests_ce/conftest.py")),
        "excluded tests_ce/conftest.py must not hold production rules"
    );
    assert!(
        excluded_survey
            .unknowns
            .iter()
            .any(|gap| gap.payload().data().file.as_deref() == Some("scripts/bootstrap.py")),
        "non-excluded scripts/bootstrap.py must still emit an outside hold"
    );
}

#[test]
fn out_of_scan_fixtures_omit_parse_gaps_while_in_scope_malformed_files_keep_them() {
    // Positive control: malformed `.scr.py` / `fixtures/` files outside scan roots emit no whole-scope gap,
    // both with `scan.exclude` and without it.
    let tree_ok = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib.py", "def run() -> int:\n    return 1\n"),
        (
            "tests_ce/fixtures/script_error/indented_import.scr.py",
            "    import json\n",
        ),
    ]);
    let found_ok = surveyed_at(&tree_ok);
    assert!(
        !found_ok
            .unknowns
            .iter()
            .any(|gap| gap.payload().data().file.as_deref()
                == Some("tests_ce/fixtures/script_error/indented_import.scr.py")),
        "out-of-scan fixture must not emit a whole-scope parse gap: {:?}",
        crate::survey::targets::tests::reasons(&found_ok)
    );
    assert!(found_ok.coverage.full_scope);

    // Negative control: malformed in-scope file still emits an honest SyntaxError ExceptionGap.
    let tree_bad = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/broken.py", "    import json\n"),
    ]);
    let found_bad = surveyed_at(&tree_bad);
    assert!(found_bad.unknowns.iter().any(|gap| {
        matches!(gap.payload(), GapFact::ExceptionGap { .. })
            && gap.payload().data().file.as_deref() == Some("src/app/broken.py")
    }));
}
