// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the model holds every module for an `every_module` gap (AD-564). A literal resource
// anchor and a literal availability probe are no such gap (AD-2231, #2231). A missing edge or a
// missing gap is a false PASS, so each proven form has a counter-example that stays open.

use archkeel_facts::data::GapEffect;

use crate::survey::targets::tests::{reasons, surveyed};
use crate::survey::Survey;

fn client(source: &str) -> Survey {
    surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/service.py", ""),
        ("src/app/client.py", source),
    ])
}

/// The reasons of the gaps that can change the code of every module.
fn every_module(found: &Survey) -> Vec<String> {
    found
        .unknowns
        .iter()
        .filter(|gap| gap.payload().data().effect == Some(GapEffect::EveryModule))
        .filter_map(|gap| gap.payload().data().reason.clone())
        .collect()
}

fn edge(found: &Survey, target: &str) -> bool {
    found.imports.iter().any(|record| {
        let data = record.payload().data();
        data.source_module.as_str() == "app.client" && data.target_module.as_str() == target
    })
}

#[test]
fn a_literal_anchor_is_an_edge_to_its_package_and_no_import_system_effect() {
    for source in [
        "from importlib.resources import files\n\ndef f():\n    return files(\"app.service\")\n",
        "from importlib.resources import files\nROOT = files(\"app.service\").joinpath(\"demos\")\n",
        "from importlib.resources import files as lookup\n\ndef f():\n    return lookup(f\"app.service\")\n",
        "from importlib.resources import files\nfrom importlib.resources.abc import Traversable\n\ndef f() -> Traversable:\n    return files(\"app.service\")\n",
    ] {
        let found = client(source);
        assert_eq!(every_module(&found), Vec::<String>::new(), "{source}");
        assert!(edge(&found, "app.service"), "{source}");
    }
}

/// The anchor edge is no fixed runtime load: AD-1770 closes its loader set without resource
/// anchors. A literal `import_module` call stays one (control).
#[test]
fn a_literal_anchor_is_no_fixed_runtime_load() {
    let fixed = |source: &str, target: &str| {
        client(source).imports.iter().any(|record| {
            let data = record.payload().data();
            data.target_module.as_str() == target && data.fixed_runtime_load
        })
    };
    let anchor = "from importlib.resources import files\nfiles(\"app.service\")\n";
    assert!(edge(&client(anchor), "app.service"));
    assert!(!fixed(anchor, "app.service"));
    let call = "import importlib\nimportlib.import_module(\"app.service\")\n";
    assert!(fixed(call, "app.service"));
}

#[test]
fn a_literal_top_level_probe_is_no_site() {
    for source in [
        "from importlib.util import find_spec\nX = find_spec(\"fastmcp\") is None\n",
        "from importlib.util import find_spec\n\ndef f():\n    return find_spec(\"fastmcp\") is not None\n",
        "from importlib.util import find_spec as spec\nX = None is spec(\"fastmcp\")\n",
        "from importlib.util import find_spec\nif find_spec(\"app\") is None:\n    pass\n",
    ] {
        assert_eq!(reasons(&client(source)), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn an_unproved_anchor_or_probe_keeps_its_site() {
    for source in [
        // A dotted name imports its parent package.
        "from importlib.util import find_spec\nX = find_spec(\"app.service\") is None\n",
        // The spec leaves the call: its loader can create a module.
        "from importlib.util import find_spec\nX = find_spec(\"fastmcp\")\n",
        "from importlib.util import find_spec\nX = find_spec(\"fastmcp\") == None\n",
        "from importlib.util import find_spec\nX = find_spec(\"fastmcp\") is None is sink\n",
        "from importlib.util import find_spec\nX = find_spec(\"fastmcp\", None) is None\n",
        "from importlib.util import find_spec\nX = find_spec(name) is None\n",
        "import importlib.util\nX = importlib.util.find_spec(\"fastmcp\") is None\n",
        // A computed anchor can name any module.
        "from importlib.resources import files\nfiles(name)\n",
        "from importlib.resources import files\nfiles(\"ap\" + \"p\")\n",
        "from importlib.resources import files\nfiles(f\"{name}\")\n",
        "from importlib.resources import files\nfiles(anchor=\"app\")\n",
        "from importlib.resources import files\nfiles(\".service\")\n",
        // A rebound or handed-out callable is no proven binding.
        "from importlib.resources import files\nfiles = other\nfiles(\"app\")\n",
        "from importlib.resources import files\n\ndef f(files):\n    return files(\"app\")\n",
        "from importlib.resources import files\nfrom other import *\nfiles(\"app\")\n",
        "from importlib.resources import files\ncallback = files\ncallback(\"app\")\n",
        "import importlib.resources\nimportlib.resources.files(\"app\")\n",
        // An anchor that names import state imports it.
        "from importlib.resources import files\nfiles(\"site\")\n",
    ] {
        assert!(!every_module(&client(source)).is_empty(), "{source}");
    }
}

/// A re-exported `files` is the binding of another module: its proof is not local.
#[test]
fn a_reexported_lookup_keeps_its_site() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        (
            "src/app/service.py",
            "from importlib.resources import files\n",
        ),
        (
            "src/app/client.py",
            "from app.service import files\nfiles(\"app\")\n",
        ),
    ]);
    assert!(!every_module(&found).is_empty());
}

#[test]
fn a_custom_finder_of_the_scan_keeps_its_effect_beside_a_literal_anchor() {
    let source = "import sys\nfrom importlib.resources import files\nsys.meta_path.insert(0, Finder())\nfiles(\"app.service\")\n";
    let found = client(source);
    assert!(edge(&found, "app.service"));
    assert!(every_module(&found)
        .iter()
        .any(|reason| reason.starts_with("import_system_change")));
}

#[test]
fn a_scanned_root_that_shadows_importlib_keeps_each_site() {
    for source in [
        "from importlib.resources import files\nfiles(\"app.service\")\n",
        "from importlib.util import find_spec\nX = find_spec(\"fastmcp\") is None\n",
    ] {
        let found = surveyed(&[
            ("src/app/__init__.py", ""),
            ("src/app/service.py", ""),
            ("src/app/client.py", source),
            ("src/importlib/__init__.py", ""),
        ]);
        assert!(!every_module(&found).is_empty(), "{source}");
    }
}

/// An outside script that reads the resources of a scanned package hands out no module, so it
/// withholds nothing. A literal import call still hands out the module (AD-1049).
#[test]
fn an_outside_anchor_withholds_nothing_and_an_outside_import_call_still_does() {
    let withheld = |script: &str| {
        let found = surveyed(&[
            ("src/app/__init__.py", ""),
            ("src/app/service.py", "def f(): ...\n"),
            ("scripts/run.py", script),
        ]);
        reasons(&found)
            .into_iter()
            .filter(|reason| reason.starts_with("outside_file_withholds_symbols"))
            .collect::<Vec<_>>()
    };
    let anchor = "from importlib.resources import files\nprint(files(\"app.service\"))\n";
    assert_eq!(withheld(anchor), Vec::<String>::new());
    let call = "import importlib\nm = importlib.import_module(\"app.service\")\n";
    assert!(!withheld(call).is_empty());
}
