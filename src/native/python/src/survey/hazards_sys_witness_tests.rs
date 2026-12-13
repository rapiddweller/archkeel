// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The witness of a `sys.modules` read names its receiver (AD-3926, #2663): a rebound `sys` is no
//! more the standard module, so an approval of the exact site must not apply to it.

use archkeel_facts::data::RuntimeWitness;

use super::super::targets::tests::surveyed;

/// The whole witness (anchor and operation digest) of each `sys.modules` gap of one module.
fn anchors(body: &str) -> Vec<RuntimeWitness> {
    let survey = surveyed(&[("src/app/__init__.py", ""), ("src/app/client.py", body)]);
    survey
        .unknowns
        .iter()
        .filter_map(|gap| {
            let data = gap.payload().data();
            let named = data.trojan_horse.as_ref()?.site_name.as_deref() == Some("sys.modules");
            named.then_some(data.runtime_site.as_ref()?.witness.clone())
        })
        .collect()
}

fn one(body: &str) -> RuntimeWitness {
    let found = anchors(body);
    assert_eq!(found.len(), 1, "{body}");
    found.into_iter().next().expect("one anchor")
}

#[test]
fn a_clean_sys_import_keeps_its_stable_witness() {
    // Pinned: an approval of a site with a unique `import sys` must not go stale.
    assert_eq!(
        one("import sys\nok = sys.modules.get(\"pandas\")\n"),
        RuntimeWitness::ExactOperation {
            anchor: "3d3332cc90bb2b3139d8d44ab50dea766aabe54bbeb62aba4ec8da993618b485".into(),
            digest: "59a4375c88d0f259a2975f40291b42010e68051d3b6ff403add9b7e7b79fa7f0".into(),
        }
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

#[test]
fn a_lexical_rebind_by_import_or_class_body_changes_the_witness() {
    let clean = "import sys\n\ndef f():\n    return sys.modules.get(\"x\")\n";
    let control = "import sys\n\ndef f():\n    import sys\n    return sys.modules.get(\"x\")\n";
    // A local re-import binds the same module: the whole witness stays, and it is the clean one.
    assert_eq!(one(control), one(clean));
    assert_eq!(
        one("import sys\n\ndef f():\n    import sys\n    return sys.modules.get(\"pandas\")\n"),
        one("import sys\n\ndef f():\n    return sys.modules.get(\"pandas\")\n"),
    );
    let mixed =
        "import sys\n\ndef f(o):\n    import sys\n    sys = o\n    return sys.modules.get(\"x\")\n";
    assert_ne!(one(mixed), one(clean));
    let other =
        "import sys\n\ndef f():\n    import other as sys\n    return sys.modules.get(\"x\")\n";
    assert_ne!(one(other), one(clean));
    let class = "import sys\n\nclass C:\n    sys = other\n    value = sys.modules.get(\"x\")\n";
    let plain = "import sys\n\nclass C:\n    value = sys.modules.get(\"x\")\n";
    assert_ne!(one(class), one(plain));
}
