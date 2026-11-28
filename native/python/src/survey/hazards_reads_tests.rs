// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The typed reads of `hazards_reads.rs` (#2231, AD-1610): the sites of a file of the scan. Each
//! counter-example keeps its site; a file outside the scan keeps every site (AD-1211).

use std::collections::HashSet;

use crate::survey::binders::Binders;
use crate::survey::hazards::{sites, Reexports, Site, LITERAL};
use crate::survey::literal::Proof;

fn found(source: &str, outside: bool) -> Vec<Site> {
    let tree = crate::test_tree(source, 14).expect("valid probe");
    let mut proof = Proof::default();
    proof.outside = outside;
    sites(
        &tree,
        proof,
        &Binders::of(&tree),
        &HashSet::new(),
        &Reexports::new(),
    )
}

/// The sites that the survey keeps for a module that no other module imports from: a statement that
/// only a typed read needs (`typed`) is no site then (`mod.rs`, `hazards::exposed`).
fn gaps(source: &str) -> Vec<(&'static str, String)> {
    let all = found(source, false);
    all.into_iter()
        .filter(|s| !s.typed)
        .map(|s| (s.kind, s.detail))
        .collect()
}

#[test]
fn a_typed_read_with_a_proven_receiver_is_no_gap() {
    for source in [
        "import importlib.util\nx = importlib.util.find_spec('zzz') is None\n",
        "import importlib.util\nimport importlib.metadata\nx = importlib.util.find_spec('z')\n",
        "import importlib.metadata\nx = importlib.metadata.version(name)\n",
        "from importlib.abc import Traversable\ndef f(t: Traversable): pass\n",
        "from importlib.resources.abc import Traversable\ndef f(t: Traversable): pass\n",
    ] {
        assert!(gaps(source).is_empty(), "{source}: {:?}", gaps(source));
    }
}

#[test]
fn a_from_import_of_a_typed_callable_is_no_site_when_each_use_is_a_typed_read() {
    for source in [
        "from importlib.util import find_spec\nx = find_spec('a')\ny = find_spec('b') is None\n",
        "from importlib.util import find_spec as spec\nx = spec('a')\n",
    ] {
        assert!(gaps(source).is_empty(), "{source}: {:?}", gaps(source));
    }
    let source = "from importlib.resources import files\nr = files('a.b')\ns = files('c')\n";
    let found = gaps(source);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|site| site.0 == LITERAL), "{found:?}");
    // The statement alone is no site either: a module that uses the name is read where it uses it.
    assert!(gaps("from importlib.resources import files\n").is_empty());
}

#[test]
fn a_literal_files_call_is_an_import_edge_and_no_gap() {
    for (source, target) in [
        (
            "import importlib.resources\nr = importlib.resources.files('a.b')\n",
            "a.b",
        ),
        (
            "import importlib.resources\nr = importlib.resources.files('a')\n",
            "a",
        ),
    ] {
        assert_eq!(gaps(source), vec![(LITERAL, target.to_owned())], "{source}");
    }
}

#[test]
fn each_other_form_keeps_its_gap() {
    for source in [
        // The name can be a package above: `find_spec` imports it. A computed name is any module.
        "import importlib.util\nx = importlib.util.find_spec('a.b')\n",
        "import importlib.util\nx = importlib.util.find_spec(name)\n",
        "import importlib.util\nx = importlib.util.find_spec('a', 'b')\n",
        "import importlib.util\nx = importlib.util.find_spec(name='a')\n",
        "import importlib.util\nx = importlib.util.find_spec('.a')\n",
        "import importlib.resources\nr = importlib.resources.files(name)\n",
        "import importlib.resources\nr = importlib.resources.files('a b')\n",
        "import importlib.resources\nr = importlib.resources.files('a', 'b')\n",
        "import importlib.resources\nr = importlib.resources.files(anchor='a')\n",
        // The loader functions of the same module, and a spec that is used.
        "import importlib.util\nm = importlib.util.module_from_spec(spec)\n",
        "import importlib.util\nimportlib.util.find_spec('a').loader.exec_module(m)\n",
        "import importlib.util\nm = importlib.util.spec_from_file_location('a', p)\n",
        // A read that is not a call, and a value that is passed on.
        "import importlib.util\nf = importlib.util.find_spec\n",
        "import importlib.resources\nf = importlib.resources.files\n",
        "import importlib.metadata\nf = importlib.metadata.entry_points()\n",
        // An alias, a from-import: the import statement is a site, as before (AD-574).
        "import importlib.util as u\nx = u.find_spec('a')\n",
        "from importlib.util import find_spec\nx = find_spec(name)\n",
        "from importlib.util import find_spec\nx = find_spec('a')\ny = find_spec\n",
        "from importlib.util import find_spec\nfind_spec('a')\nfind_spec('a.b')\n",
        "from importlib.resources import files\nr = files(name)\n",
        "from importlib.resources import files\nr = files('a')\nf = files\n",
        "from importlib.resources import files as f\ng = f\n",
        "from importlib.resources import files\nfiles = other\nr = files('a')\n",
        "from importlib.resources import files\nfrom elsewhere import *\nr = files('a')\n",
        // The receiver is not proven.
        "import importlib.util\nimportlib = other\nx = importlib.util.find_spec('a')\n",
        "import importlib.util\nfrom elsewhere import *\nx = importlib.util.find_spec('a')\n",
        "import importlib.util\ndef f(importlib):\n    return importlib.util.find_spec('a')\n",
        "import importlib.util\nclass importlib: pass\nx = importlib.util.find_spec('a')\n",
        "import importlib.util\nimportlib.util.find_spec = other\n",
        "import importlib.util\nimportlib.util = other\n",
        "import importlib.util\nx = importlib\n",
    ] {
        assert!(!gaps(source).is_empty(), "{source}");
    }
}

#[test]
fn a_file_outside_the_scan_keeps_every_site() {
    // An outside file holds nothing only inside the closed grammar (AD-1211); the typed reads of
    // a file of the scan do not apply to it.
    for source in [
        "import importlib.util\nx = importlib.util.find_spec('zzz') is None\n",
        "import importlib.resources\nr = importlib.resources.files('a')\n",
        "import importlib.metadata\nx = importlib.metadata.version('a')\n",
    ] {
        assert!(!found(source, true).is_empty(), "{source}");
        assert!(found(source, true).iter().all(|s| !s.typed), "{source}");
        assert!(gaps(source).iter().all(|s| s.0 == LITERAL), "{source}");
    }
}

#[test]
fn a_name_that_no_import_binds_is_no_typed_read() {
    // A class of the module called `importlib` is bound once, but it is no import of the library:
    // `importlib.resources.files("a.b")` is its own method and imports nothing.
    let source = "class importlib:\n    class resources:\n        @staticmethod\n        def files(x):\n            return x\n\nr = importlib.resources.files('a.b')\n";
    assert!(
        gaps(source).iter().all(|site| site.0 != LITERAL),
        "{:?}",
        gaps(source)
    );
    assert!(!gaps(source).is_empty());
}

#[test]
fn a_replaced_callable_is_no_typed_read() {
    // The call returns the text: it imports nothing, so no literal edge.
    let source = "import importlib.resources\nimportlib.resources.files = lambda n: n\nr = importlib.resources.files('a.b')\n";
    assert!(
        gaps(source).iter().all(|site| site.0 != LITERAL),
        "{:?}",
        gaps(source)
    );
}
