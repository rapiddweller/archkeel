// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The witness of a `sys.modules` read names its receiver (AD-3926, #2663): a rebound `sys` is no
//! more the standard module, so an approval of the exact site must not apply to it.

use super::super::targets::tests::surveyed;

/// The anchors of the import-system gaps of one module.
fn anchors(body: &str) -> Vec<String> {
    let survey = surveyed(&[("src/app/__init__.py", ""), ("src/app/client.py", body)]);
    survey
        .unknowns
        .iter()
        .filter_map(|gap| {
            let data = gap.payload().data();
            let named = data.trojan_horse.as_ref()?.site_name.as_deref() == Some("sys.modules");
            named.then_some(data.runtime_site.as_ref()?.witness.anchor().to_owned())
        })
        .collect()
}

fn one(body: &str) -> String {
    let found = anchors(body);
    assert_eq!(found.len(), 1, "{body}");
    found.into_iter().next().expect("one anchor")
}

#[test]
fn a_clean_sys_import_keeps_its_stable_witness() {
    // Pinned: an approval of a site with a unique `import sys` must not go stale.
    assert_eq!(
        one("import sys\nok = sys.modules.get(\"pandas\")\n"),
        "3d3332cc90bb2b3139d8d44ab50dea766aabe54bbeb62aba4ec8da993618b485"
    );
    let inside = "import sys\n\ndef f(o):\n    return sys.modules.get(\"pandas\")\n";
    let again = format!("# a comment\n{inside}");
    assert_eq!(one(inside), one(&again));
}

#[test]
fn a_module_level_rebind_changes_the_witness() {
    let clean = one("import sys\nok = sys.modules.get(\"pandas\")\n");
    for body in [
        "import sys\nsys = other\nok = sys.modules.get(\"pandas\")\n",
        "import sys\nok = sys.modules.get(\"pandas\")\nsys = other\n",
        "import sys\nimport sys\nok = sys.modules.get(\"pandas\")\n",
        "import sys\nif a:\n    sys = other\nok = sys.modules.get(\"pandas\")\n",
        "import sys\nfrom x import *\nok = sys.modules.get(\"pandas\")\n",
        "import sys\n\ndef g():\n    global sys\n    sys = other\n\nok = sys.modules.get(\"pandas\")\n",
    ] {
        assert_ne!(one(body), clean, "{body}");
    }
}

#[test]
fn a_function_that_binds_sys_changes_the_witness() {
    let clean = one("import sys\n\ndef f(o):\n    return sys.modules.get(\"pandas\")\n");
    for body in [
        "import sys\n\ndef f(sys):\n    return sys.modules.get(\"pandas\")\n",
        "import sys\n\ndef f(o):\n    sys = o\n    return sys.modules.get(\"pandas\")\n",
        "import sys\n\ndef f(*, sys=None):\n    return sys.modules.get(\"pandas\")\n",
    ] {
        let found = anchors(body);
        assert!(found.iter().all(|anchor| *anchor != clean), "{body}");
        assert!(!found.is_empty(), "{body}");
    }
    let lambda = one("import sys\nf = lambda sys: sys.modules.get(\"pandas\")\n");
    assert_ne!(
        lambda,
        one("import sys\nf = lambda o: sys.modules.get(\"pandas\")\n")
    );
}
