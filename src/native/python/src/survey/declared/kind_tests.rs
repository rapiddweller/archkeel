// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the kind of a class with a base of another module (#2129). The plants that run under
// CPython and the core are in `tests/test_cli_python_class_kind_project.py`.

use archkeel_facts::{FactData, SymbolFact};

use super::super::*;
use crate::module::Module;

fn module(name: &str, text: &str) -> Module {
    let path = format!("{}.py", name.replace('.', "/"));
    Module::new(
        path,
        name.into(),
        text.into(),
        crate::test_tree(text, 12).expect("fixture parses"),
    )
}

/// The base targets of each class record of the module `name`, after a project pass over `files`.
fn targets(files: &[(&str, &str)], name: &str) -> Vec<(String, Vec<String>)> {
    let modules: Vec<Module> = files.iter().map(|(n, t)| module(n, t)).collect();
    let binders: Vec<Binders> = modules.iter().map(|m| Binders::of(&m.tree)).collect();
    let bounds: Vec<_> = modules.iter().map(|m| Bound::of(&m.tree.body)).collect();
    let table = project(&modules, &binders, &bounds, |_, _| true);
    let at = modules.iter().position(|m| m.name == name).unwrap();
    let found = records(
        &modules[at],
        &binders[at],
        &bounds[at],
        None,
        (&mut EvidenceMap::new(), &table, None),
    );
    let mut all = Vec::new();
    for record in &found.records {
        if let SymbolFact::Class(data) = record.payload() {
            let name = record
                .payload()
                .fields()
                .qualified_name
                .unwrap_or_default()
                .to_owned();
            let bases = data
                .base_declarations
                .iter()
                .flat_map(|base| base.targets.clone())
                .collect();
            all.push((name, bases));
        }
    }
    all.sort();
    all
}

const BASE: (&str, &str) = ("app.base", "class Base:\n    pass\n");
const DERIVED: (&str, &str) = (
    "app.derived",
    "from app.base import Base\n\n\nclass D(Base):\n    pass\n",
);

#[test]
fn a_base_of_another_module_gives_the_kind_and_names_its_definition() {
    let found = targets(&[BASE, DERIVED], "app.derived");
    assert_eq!(
        found,
        [("app.derived.D".to_owned(), vec!["app.base.Base".to_owned()])]
    );
}

#[test]
fn a_class_with_a_base_of_another_module_keeps_written_members() {
    let derived = (
        "app.derived",
        "from app.base import Base\n\n\nclass D(Base):\n    x: int\n\n    def m(self, a: int) -> int:\n        return a\n",
    );
    let modules: Vec<Module> = [BASE, derived].iter().map(|(n, t)| module(n, t)).collect();
    let binders: Vec<Binders> = modules.iter().map(|m| Binders::of(&m.tree)).collect();
    let bounds: Vec<_> = modules.iter().map(|m| Bound::of(&m.tree.body)).collect();
    let table = project(&modules, &binders, &bounds, |_, _| true);
    let found = records(
        &modules[1],
        &binders[1],
        &bounds[1],
        None,
        (&mut EvidenceMap::new(), &table, None),
    );
    let names: Vec<_> = found
        .records
        .iter()
        .filter_map(|r| r.payload().fields().qualified_name.map(str::to_owned))
        .collect();
    assert_eq!(names, ["app.derived.D", "app.derived.D.m"]);
}

#[test]
fn a_local_subclass_of_a_class_with_a_foreign_base_keeps_written_members() {
    let derived = (
        "app.derived",
        "from app.base import Base\n\n\nclass Middle(Base):\n    pass\n\n\nclass D(Middle):\n    def m(self, a: int) -> int:\n        return a\n",
    );
    let modules: Vec<Module> = [BASE, derived].iter().map(|(n, t)| module(n, t)).collect();
    let binders: Vec<Binders> = modules.iter().map(|m| Binders::of(&m.tree)).collect();
    let bounds: Vec<_> = modules.iter().map(|m| Bound::of(&m.tree.body)).collect();
    let table = project(&modules, &binders, &bounds, |_, _| true);
    let found = records(
        &modules[1],
        &binders[1],
        &bounds[1],
        None,
        (&mut EvidenceMap::new(), &table, None),
    );
    let names: Vec<_> = found
        .records
        .iter()
        .filter_map(|r| r.payload().fields().qualified_name.map(str::to_owned))
        .collect();
    let mut names = names;
    names.sort();
    assert_eq!(
        names,
        ["app.derived.D", "app.derived.D.m", "app.derived.Middle"]
    );
}

#[test]
fn a_re_export_gives_the_module_that_defines_the_class() {
    let facade = ("app.facade", "from app.base import Base\n");
    let derived = (
        "app.derived",
        "from app.facade import Base\n\n\nclass D(Base):\n    pass\n",
    );
    let found = targets(&[BASE, facade, derived], "app.derived");
    assert_eq!(found[0].1, ["app.base.Base"]);
}

#[test]
fn a_chain_of_classes_across_three_modules_is_a_fixpoint() {
    let middle = (
        "app.middle",
        "from app.base import Base\n\n\nclass M(Base):\n    pass\n",
    );
    let derived = (
        "app.derived",
        "from app.middle import M\n\n\nclass D(M):\n    pass\n",
    );
    // The order of the modules does not matter: derived comes first here.
    let found = targets(&[derived, middle, BASE], "app.derived");
    assert_eq!(found[0].1, ["app.middle.M"]);
}

#[test]
fn a_name_bound_twice_in_a_facade_does_not_bind_the_base() {
    let other = ("app.other", "class Other:\n    pass\n");
    let facade = (
        "app.facade",
        "from app.base import Base\nfrom app.other import Other\n\nBase = Other\n",
    );
    let derived = (
        "app.derived",
        "from app.facade import Base\n\n\nclass D(Base):\n    pass\n",
    );
    assert_eq!(
        targets(&[BASE, other, facade, derived], "app.derived")[0].1,
        Vec::<String>::new()
    );
}

#[test]
fn a_module_that_is_not_admitted_gives_no_kind() {
    let modules: Vec<Module> = [BASE, DERIVED].iter().map(|(n, t)| module(n, t)).collect();
    let binders: Vec<Binders> = modules.iter().map(|m| Binders::of(&m.tree)).collect();
    let bounds: Vec<_> = modules.iter().map(|m| Bound::of(&m.tree.body)).collect();
    let table = project(&modules, &binders, &bounds, |_, m| m.name != "app.base");
    assert!(table.class("app.base", "Base").is_none());
    assert!(project(&modules, &binders, &bounds, |_, _| true)
        .class("app.base", "Base")
        .is_some());
}

#[test]
fn an_unproved_base_does_not_bind_the_derived_class() {
    for text in [
        "def d(c):\n    return c\n\n\n@d\nclass Base:\n    pass\n",
        "class Meta(type):\n    pass\n\n\nclass Base(metaclass=Meta):\n    pass\n",
        "def make():\n    return type('B', (), {})\n\n\nBase = make()\n",
        "import sys\n\nif sys.argv:\n    class Base:\n        pass\nelse:\n    class Base(int):\n        pass\n",
    ] {
        assert_eq!(targets(&[("app.base", text), DERIVED], "app.derived")[0].1, Vec::<String>::new(), "{text}");
    }
}

#[test]
fn conflicting_bases_do_not_bind_and_abc_gives_a_plain_one() {
    let mixed = (
        "app.derived",
        "from enum import Enum\nfrom typing import Protocol\n\n\nclass D(Enum, Protocol):\n    pass\n",
    );
    assert_eq!(targets(&[mixed], "app.derived")[0].1, Vec::<String>::new());
    let abc = (
        "app.abc_base",
        "from abc import ABC\n\n\nclass A(ABC):\n    pass\n",
    );
    assert_eq!(targets(&[abc], "app.abc_base")[0].1, ["abc.ABC"]);
}

#[test]
fn an_unproved_relative_or_computed_base_does_not_bind() {
    for text in [
        "from .base import Base\n\n\nclass D(Base):\n    pass\n",
        "import importlib\n\nBase = importlib.import_module('app.base').Base\n\n\nclass D(Base):\n    pass\n",
    ] {
        assert_eq!(targets(&[BASE, ("app.derived", text)], "app.derived")[0].1, Vec::<String>::new(), "{text}");
    }
}
