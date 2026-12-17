// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The import-table reads of AD-3924 are exact operations: one site, one witness, no class.
//!
//! A window pattern approves one site by its anchor and digest (AD-2451). A read-only lookup with
//! a literal key is no typed class: a change of the text or a second copy reopens it.

use archkeel_facts::data::{RuntimeSiteKind, RuntimeWitness};

use crate::survey::targets::tests::surveyed;

/// The kind and witness of each runtime site that the source states, in the order of the survey.
fn sites(source: &str) -> Vec<(RuntimeSiteKind, RuntimeWitness)> {
    let found = surveyed(&[("src/app/__init__.py", ""), ("src/app/client.py", source)]);
    found
        .unknowns
        .iter()
        .filter_map(|gap| {
            let data = gap.payload().data();
            let site = data.runtime_site.as_ref()?;
            Some((data.runtime_site_kind?, site.witness.clone()))
        })
        .collect()
}

fn digests(source: &str, kind: RuntimeSiteKind) -> Vec<(String, String)> {
    exact(source, Some(kind))
}

/// The anchor and digest of each exact site of the kind, or of every kind.
fn exact(source: &str, kind: Option<RuntimeSiteKind>) -> Vec<(String, String)> {
    sites(source)
        .into_iter()
        .filter(|(found, _)| kind.is_none_or(|kind| *found == kind))
        .filter_map(|(_, witness)| match witness {
            RuntimeWitness::ExactOperation { anchor, digest } => Some((anchor, digest)),
            RuntimeWitness::PythonWriter { .. } => None,
        })
        .collect()
}

const READ: &str = "import sys\n\ndef seed():\n    return sys.modules.get(\"pandas\")\n";

#[test]
fn a_literal_lookup_is_one_exact_import_system_site() {
    for source in [
        READ,
        "import sys\n\ndef seed():\n    return \"pandas\" in sys.modules\n",
        "import sys\n\ndef seed():\n    return sys.modules[\"pandas\"]\n",
        "import sys as s\n\ndef seed():\n    return s.modules.get(\"pandas\")\n",
    ] {
        let found = digests(source, RuntimeSiteKind::PythonImportSystem);
        assert_eq!(found.len(), 1, "{source}");
    }
}

#[test]
fn a_changed_literal_changes_the_digest_and_keeps_the_anchor_scope() {
    let first = digests(READ, RuntimeSiteKind::PythonImportSystem);
    let other = digests(
        &READ.replace("pandas", "numpy"),
        RuntimeSiteKind::PythonImportSystem,
    );
    assert_eq!((first.len(), other.len()), (1, 1));
    assert_ne!(first[0].1, other[0].1);
}

#[test]
fn a_comment_or_blank_line_keeps_the_witness() {
    let first = digests(READ, RuntimeSiteKind::PythonImportSystem);
    let moved = format!("# note\n\n{}", READ.replace("return", "# why\n    return"));
    assert_eq!(first, digests(&moved, RuntimeSiteKind::PythonImportSystem));
}

#[test]
fn a_second_equal_site_in_one_item_shares_the_anchor() {
    let copy = "import sys\n\ndef seed():\n    sys.modules.get(\"pandas\")\n    sys.modules.get(\"pandas\")\n";
    let found = digests(copy, RuntimeSiteKind::PythonImportSystem);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0], found[1], "equal copies must be ambiguous");
}

#[test]
fn each_other_form_of_the_table_access_is_a_site_with_another_witness() {
    let read = digests(READ, RuntimeSiteKind::PythonImportSystem);
    for source in [
        "import sys\n\ndef seed(n):\n    return sys.modules.get(n)\n",
        "import sys\n\ndef seed():\n    sys.modules[\"pandas\"] = object()\n",
        "import sys\n\ndef seed():\n    del sys.modules[\"pandas\"]\n",
        "import sys\n\ndef seed():\n    return sys.modules.setdefault(\"pandas\", None)\n",
        "import sys\n\ndef seed():\n    return sys.modules.pop(\"pandas\")\n",
        "import sys\n\ndef seed():\n    return [name for name in sys.modules]\n",
        "import sys\n\ndef seed():\n    return list(sys.modules.items())\n",
        "from sys import modules\n\ndef seed():\n    return modules.get(\"pandas\")\n",
        "import sys\nmodules = sys.modules\n\ndef seed():\n    return modules.get(\"pandas\")\n",
    ] {
        let found = exact(source, None);
        assert!(!found.is_empty(), "the use must stay a site: {source}");
        assert!(
            !found.iter().any(|site| read.contains(site)),
            "the use must not share the witness of the reviewed read: {source}"
        );
    }
}

/// The reason (`kind: detail`) and kind of each site that the source states.
fn reasons(source: &str) -> Vec<(String, RuntimeSiteKind)> {
    let found = surveyed(&[("src/app/__init__.py", ""), ("src/app/client.py", source)]);
    found
        .unknowns
        .iter()
        .filter_map(|gap| {
            let data = gap.payload().data();
            data.runtime_site.as_ref()?;
            Some((data.reason.clone()?, data.runtime_site_kind?))
        })
        .collect()
}

/// A mutator chained on the read adds its own site beside the import-table site. Each site has
/// its own hazard, so no approval of the read closes the mutator.
#[test]
fn a_mutator_chained_on_the_read_adds_a_second_site() {
    let source =
        "import sys\n\ndef seed():\n    return sys.modules.get(\"pandas\").__dict__.update(a=1)\n";
    let found = reasons(source);
    assert_eq!(
        found,
        [
            (
                "import_system_change: sys.modules".to_owned(),
                RuntimeSiteKind::PythonImportSystem
            ),
            (
                "dynamic_import: __dict__".to_owned(),
                RuntimeSiteKind::PythonRuntime
            ),
        ],
        "{source}"
    );
    // The read keeps its witness, so its entry still applies. Only the mutator site is new and
    // it has a witness of its own, so the open window is the mutator.
    let witnesses = exact(source, None);
    let read = exact(READ, None);
    assert_eq!(witnesses.len(), 2);
    assert_eq!(witnesses[0], read[0]);
    assert_ne!(witnesses[1], read[0]);
}

/// A loader chained on the read is reported as the loader hazard. The survey emits no separate
/// import-table site for it, so the one site is the open window and the read's entry cannot apply.
#[test]
fn a_loader_chained_on_the_read_is_its_own_loader_site() {
    let source = "import sys\n\ndef seed():\n    return sys.modules.get(\"pandas\").__loader__.exec_module(x)\n";
    assert_eq!(
        reasons(source),
        [(
            "dynamic_import: __loader__".to_owned(),
            RuntimeSiteKind::PythonRuntime
        )],
        "{source}"
    );
    assert!(!exact(source, None)
        .iter()
        .any(|site| exact(READ, None).contains(site)));
}

/// #2345: a computed or dotted `find_spec` name, a spec that leaves the call and a computed
/// resource anchor are exact `python_runtime` sites. AD-2231 proves only the literal forms.
#[test]
fn find_spec_and_resource_anchors_are_exact_runtime_sites_without_a_no_load_proof() {
    for source in [
        "import importlib.util\n\ndef check(n):\n    return importlib.util.find_spec(n)\n",
        "from importlib.util import find_spec\n\ndef check():\n    return find_spec(\"a.b\")\n",
        "from importlib.util import find_spec\n\ndef check():\n    return find_spec(\"a\")\n",
        "from importlib.resources import files\n\ndef demos(n):\n    return files(n)\n",
    ] {
        let found = sites(source);
        assert!(!found.is_empty(), "{source}");
        assert!(
            found
                .iter()
                .all(|(kind, witness)| *kind == RuntimeSiteKind::PythonRuntime
                    && matches!(witness, RuntimeWitness::ExactOperation { .. })),
            "{source}"
        );
    }
}
