// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AD-1691: which classes keep their members. A base that binds `__init_subclass__` and a write
//! or an escape through an import withhold them; a module object opens only what it reaches.

use archkeel_facts::SymbolFact;

use crate::survey::targets::tests::surveyed;

const BASE: &str = "class Base:\n    pass\n";
const HOOK: &str = "class Base:\n    def __init_subclass__(cls):\n        cls.extra = 1\n";
const MODEL: &str = "from app.base import Base\nclass A(Base):\n    value: int\n";

/// The members of `app.model.A`: `None` when the survey withholds them or writes no record.
fn members(files: &[(&str, &str)]) -> Option<Vec<String>> {
    let mut all = vec![("src/app/__init__.py", "")];
    all.extend_from_slice(files);
    let found = surveyed(&all);
    let class = found.symbols.iter().find_map(|record| match &record.data {
        SymbolFact::Class(data) if data.name == "A" => Some(data.class_members.clone()),
        _ => None,
    });
    class.flatten()
}

fn model_with(other: &str) -> Option<Vec<String>> {
    let base = ("src/app/base.py", BASE);
    members(&[
        base,
        ("src/app/model.py", MODEL),
        ("src/app/other.py", other),
    ])
}

#[test]
fn a_base_of_another_module_without_a_hook_keeps_the_members() {
    let base = ("src/app/base.py", BASE);
    assert_eq!(
        members(&[base, ("src/app/model.py", MODEL)]),
        Some(vec!["value".to_owned()])
    );
}

#[test]
fn a_base_that_binds_init_subclass_withholds_the_members_of_each_subclass() {
    let hook = ("src/app/base.py", HOOK);
    assert_eq!(members(&[hook, ("src/app/model.py", MODEL)]), None);
    let middle = (
        "src/app/middle.py",
        "from app.base import Base\nclass Mid(Base):\n    pass\n",
    );
    let chain = "from app.middle import Mid\nclass A(Mid):\n    value: int\n";
    assert_eq!(members(&[hook, middle, ("src/app/model.py", chain)]), None);
    let local = "class Base:\n    def __init_subclass__(cls):\n        pass\nclass A(Base):\n    value: int\n";
    assert_eq!(members(&[("src/app/model.py", local)]), None);
}

#[test]
fn a_constant_read_through_a_module_path_withholds_only_that_module() {
    let base = ("src/app/base.py", BASE);
    let model = ("src/app/model.py", MODEL);
    let consts = ("src/app/consts.py", "NAME = 'x'\n");
    let read = ("src/app/other.py", "import app.consts as c\nX = c.NAME\n");
    assert_eq!(
        members(&[base, model, consts, read]),
        Some(vec!["value".to_owned()])
    );
    // The module of the base is reached: the base is open, so its subclass keeps no member.
    assert_eq!(model_with("import app.base as b\nX = b.NAME\n"), None);
}

#[test]
fn a_write_through_a_module_path_withholds_the_classes_it_reaches() {
    for other in [
        "import app.model as m\nm.A.value = 1\n",
        "import app.model as m\nMODULES = (m,)\n",
        "import app.model\napp.model.A.value = 1\n",
    ] {
        assert_eq!(model_with(other), None, "{other}");
    }
}

#[test]
fn a_module_object_reaches_the_classes_that_it_imports_by_name() {
    let reexport = ("src/app/reexport.py", "from app.model import A\n");
    let base = ("src/app/base.py", BASE);
    let model = ("src/app/model.py", MODEL);
    let write = (
        "src/app/other.py",
        "import app.reexport as r\nr.A.value = 1\n",
    );
    assert_eq!(members(&[base, model, reexport, write]), None);
}

#[test]
fn a_module_that_can_export_by_a_function_opens_the_scan_when_it_is_reached() {
    let lazy = (
        "src/app/lazy.py",
        "def __getattr__(name):\n    return None\n",
    );
    let base = ("src/app/base.py", BASE);
    let model = ("src/app/model.py", MODEL);
    let write = ("src/app/other.py", "import app.lazy as l\nl.A.value = 1\n");
    assert_eq!(members(&[base, model, lazy, write]), None);
}

#[test]
fn a_value_that_a_write_stores_escapes_but_only_the_target_opens() {
    let store = "from app.model import A\ndef f(t):\n    object.__setattr__(t, 'k', A)\n";
    assert_eq!(model_with(store), None, "the stored class escapes by name");
    let unrelated = "class Other:\n    pass\ndef f(t):\n    object.__setattr__(t, 'k', Other)\n";
    assert_eq!(model_with(unrelated), Some(vec!["value".to_owned()]));
    let target = "from app.base import Base\ndef f():\n    setattr(Base, 'x', 1)\n";
    assert_eq!(
        model_with(target),
        None,
        "a written imported class opens the scan"
    );
}

#[test]
fn an_aliased_re_export_is_followed_to_the_class() {
    let base = ("src/app/base.py", BASE);
    let model = ("src/app/model.py", MODEL);
    let first = ("src/app/reexport.py", "from app.model import A as B\n");
    let second = ("src/app/facade.py", "from app.reexport import B as C\n");
    let write = (
        "src/app/other.py",
        "import app.facade as r\nr.C.value = 1\n",
    );
    assert_eq!(members(&[base, model, first, second, write]), None);
}

#[test]
fn two_unaliased_dotted_imports_of_one_package_do_not_name_one_module() {
    for other in [
        "import app.base\nimport app.model\napp.model.A.value = 1\n",
        "import app.model\nimport app.base\napp.model.A.value = 1\n",
        "import app.base\nimport app.model\nMODULES = (app.model,)\n",
    ] {
        assert_eq!(model_with(other), None, "{other}");
    }
}

#[test]
fn a_call_through_an_unaliased_dotted_import_withholds_nothing() {
    let other = "import app.base\nimport app.model\nitem = app.model.A()\n";
    assert_eq!(model_with(other), Some(vec!["value".to_owned()]));
}

#[test]
fn an_alias_that_another_statement_binds_again_names_no_module() {
    let other = "import app.model as m\nm.A.value = 1\nimport app.base as m\n";
    assert_eq!(model_with(other), None);
}

#[test]
fn a_base_that_a_write_or_an_escape_can_hook_opens_its_subclasses() {
    for other in [
        "import app.base as b\nb.Base.__init_subclass__ = classmethod(lambda cls: None)\n",
        "from app.base import Base\nREGISTRY = [Base]\n",
    ] {
        assert_eq!(model_with(other), None, "{other}");
    }
}
