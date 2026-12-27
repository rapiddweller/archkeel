// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the kind of a class with a base of another module (#2129). The plants that run under
// CPython and the core are in `tests/test_cli_python_class_kind_project.py`.

use archkeel_facts::{FactData, SymbolFact};

use super::super::*;
use crate::module::Module;

#[path = "guarded_annotation_tests.rs"]
mod guarded_annotations;
#[path = "project_annotation_tests.rs"]
mod project_annotations;
#[path = "standard_write_tests.rs"]
mod standard_writes;

fn annotation_held(version: &str, source: &str, use_site: &str, extra: &[(&str, &str)]) -> bool {
    use crate::survey::targets::tests::survey_version;
    use archkeel_facts::ConstructFact;
    use archkeel_source::test_tree::Tree;

    let page = format!("from app.types import Value\nx: {use_site}\n");
    let mut files = vec![
        ("src/app/__init__.py", ""),
        ("src/app/types.py", source),
        ("src/app/page.py", &page),
    ];
    files.extend_from_slice(extra);
    let survey = survey_version(
        &Tree::new(&files),
        (&["src"], "app"),
        false,
        (
            version,
            &[
                "abc",
                "contextvars",
                "dataclasses",
                "decimal",
                "enum",
                "logging",
                "os",
                "typing",
            ],
        ),
    );
    survey.constructs.iter().any(|row| matches!(row.payload(),
        ConstructFact::UnseenForm(data) if data.owner == "app.page" && data.construct == "any_annotation"))
}

#[test]
fn only_the_verified_dataclass_factory_preserves_the_annotation_class() {
    let source =
        "from dataclasses import dataclass as dc\n@dc(frozen=True)\nclass Value:\n    x: int\n";
    assert!(!annotation_held("3.11.0", source, "Value | None", &[]));
    let bare = "from dataclasses import dataclass\n@dataclass\nclass Value:\n    x: str = 'a'\n";
    assert!(!annotation_held("3.11.0", bare, "Value", &[]));
    let eager = source.replace("x: int", "x: int | None");
    let deferred = format!("from __future__ import annotations\n{eager}");
    assert!(!annotation_held("3.11.0", &eager, "Value", &[]));
    assert!(annotation_held(
        "3.11.0",
        &eager.replace("int | None", "missing | None"),
        "Value",
        &[]
    ));
    assert!(!annotation_held("3.11.0", &deferred, "Value", &[]));
    assert!(annotation_held("3.14.0", source, "Value", &[]));
    for (path, text) in [
        (
            "src/dataclasses.py",
            "def dataclass(**kw): return lambda cls: Any\n",
        ),
        (
            "src/dataclasses/__init__.py",
            "def dataclass(**kw): return lambda cls: Any\n",
        ),
        (
            "src/app/change.py",
            "import dataclasses as d\nd.dataclass = replacement\n",
        ),
        (
            "src/app/change.py",
            "import dataclasses as d\nd._process_class = replacement\n",
        ),
        (
            "src/app/change.py",
            "import sys\nsys.modules['dataclasses'] = fake\n",
        ),
        (
            "src/app/change.py",
            "import sys as s\ns.modules['dataclasses'] = fake\n",
        ),
        ("src/app/change.py", "import dataclasses as d\nreplace(d)\n"),
        (
            "src/app/change.py",
            "from dataclasses import fields\nfields.__globals__['_process_class'] = fake\n",
        ),
        (
            "src/app/change.py",
            "import app.types as t\nt.Value = Any\n",
        ),
    ] {
        assert!(
            annotation_held("3.11.0", source, "Value", &[(path, text)]),
            "{text}"
        );
    }
    for definition in [
        "dc = replace\n@dc(frozen=True)\nclass Value: pass",
        "expose(dc)\n@dc(frozen=True)\nclass Value: pass",
        "dc().__globals__['_process_class'] = replace\n@dc(frozen=True)\nclass Value: pass",
        "@dc(replace)\nclass Value: pass",
        "@dc(frozen=flag)\nclass Value: pass",
        "@dc(**kw)\nclass Value: pass",
        "@replace\n@dc(frozen=True)\nclass Value: pass",
        "@dc(frozen=True)\nclass Value(Base): pass",
        "@dc(frozen=True)\nclass Value(metaclass=Meta): pass",
        "@dc(frozen=True)\nclass Value:\n    def __class_getitem__(cls, key): return Any",
        "@dc(frozen=True)\nclass Value:\n    x: (__class_getitem__ := lambda cls, key: Any)",
        "@dc(frozen=True)\nclass Value:\n    x: locals().update(__class_getitem__=lambda cls, key: Any)",
        "@dc(frozen=True)\nclass Value: pass\nValue.__class_getitem__ = lambda key: Any",
        "@dc(frozen=True)\nclass Value: pass\nValue = Any",
    ] {
        let provider = format!("from dataclasses import dataclass as dc\n{definition}\n");
        assert!(
            annotation_held("3.11.0", &provider, "Value[int]", &[]),
            "{definition}"
        );
    }
}

#[test]
fn standard_annotations_need_a_verified_result() {
    for source in [
        "from dataclasses import dataclass as dc\n@dc(frozen=True, slots=True)\nclass Value:\n    x: int | None",
        "from enum import StrEnum, unique\n@unique\nclass Value(StrEnum):\n    A = 'a'",
        "from enum import IntEnum\nclass Value(IntEnum):\n    A = 1",
        "from typing import TypedDict\nclass Value(TypedDict, total=False):\n    key: int",
        "from typing import Protocol, runtime_checkable\n@runtime_checkable\nclass Value(Protocol): pass",
        "from typing import TypeVar\nValue = TypeVar('Value')",
        "from typing import ParamSpec\nValue = ParamSpec('Value')",
        "from typing import TypeVarTuple\nValue = TypeVarTuple('Value')",
        "from typing import NewType\nValue = NewType('Value', int)",
        "from typing import Literal\nValue = Literal['Any', 'other']",
        "from typing import Annotated\nValue = Annotated[list[int], 'Any']",
        "from typing import Callable\nValue = Callable[[int], tuple[str, ...]]",
        "from decimal import Decimal as Value",
        "from os import PathLike as Value",
        "from logging import LogRecord as Value",
        "from contextvars import Token as Value",
    ] {
        for version in ["3.11.0", "3.12.0", "3.13.0"] {
            assert!(!annotation_held(version, source, "Value | None", &[]), "{source} {version}");
        }
        assert!(annotation_held("3.14.0", source, "Value", &[]), "{source}");
    }
}

#[test]
fn unverified_standard_results_keep_the_importer_hold() {
    for source in [
        concat!("from typing import Any\nfrom dataclasses import dataclass\n",
            "class Meta(type):\n    def __new__(m,n,b,d):\n",
            "        return Any if '__slots__' in d else super().__new__(m,n,b,d)\n",
            "@dataclass(slots=True)\nclass Value(metaclass=Meta):\n    x: int"),
        "from dataclasses import dataclass\n@dataclass(slots=True)\nclass Value(Base): pass",
        "from typing import TypedDict, Any\nclass Value(TypedDict):\n    x: Any",
        "from typing import TypeVar, Any\nValue = TypeVar('Value', int, Any)",
        "from typing import TypeVar, Any\nValue = TypeVar('Value', default=Any)",
        "from typing import NewType, Any\nValue = NewType('Value', Any)",
        "from typing import NewType, Any\nint = Any\nValue = NewType('Value', int)",
        "from typing import Annotated, Any\nValue = Annotated[list[Any], 'tag']",
        "from typing import Callable, Any\nValue = Callable[[Any], int]",
        "from typing import Any\nlist = lambda: Any\nValue = list[int]",
        "from enum import Enum\n@replace\nclass Value(Enum): pass",
        "from enum import Enum, unique\n@unique(replace)\nclass Value(Enum): pass",
        "from typing import Protocol, runtime_checkable\n@runtime_checkable(replace)\nclass Value(Protocol): pass",
        "from typing_extensions import TypedDict\nclass Value(TypedDict):\n    x: int",
    ] {
        assert!(annotation_held("3.11.0", source, "Value", &[]), "{source}");
    }
    let decimal = "from decimal import Decimal as Value";
    for (path, code) in [
        ("src/decimal.py", "from typing import Any as Decimal"),
        ("src/app/change.py", "import decimal as d\nexpose(d)"),
        (
            "src/app/change.py",
            "import decimal as d\nfrom typing import Any\nd.Decimal = Any",
        ),
        (
            "src/app/change.py",
            "import sys\nsys.modules['decimal'] = fake",
        ),
    ] {
        assert!(annotation_held("3.11.0", decimal, "Value", &[(path, code)]));
    }
}

#[test]
fn an_imported_alias_cannot_hide_a_project_operator() {
    let meta = concat!(
        "from typing import Any, Union\n",
        "class M(type):\n",
        "    def __or__(cls, key): return Any\n",
        "    def __ror__(cls, key): return Any\n",
        "class C(metaclass=M): pass\n",
        "class Container:\n    def __class_getitem__(cls, key): return Any\n",
    );
    for expr in ["Container[int]", "C | int", "Union[C] | int", "int | C"] {
        let provider = format!("{meta}Value = {expr}\n");
        assert!(annotation_held("3.11.0", &provider, "Value", &[]), "{expr}");
    }
}

#[test]
fn only_verified_standard_bases_keep_the_annotation_proof() {
    for (version, held) in [
        ("3.11.0", false),
        ("3.12.0", false),
        ("3.13.0", false),
        ("3.14.0", true),
    ] {
        for source in [
            "from abc import ABC as Root\nclass Base(Root): pass\nclass Value(Base): pass\n",
            "from typing import Protocol\nclass Value(Protocol): pass\n",
        ] {
            assert_eq!(
                annotation_held(version, source, "Value | int", &[]),
                held,
                "{source}, {version}"
            );
        }
    }
}

#[test]
fn metaclass_subclasses_and_changed_or_shadowed_bases_keep_the_hold() {
    let abc = "from abc import ABC\nclass Value(ABC): pass\n";
    let protocol = "from typing import Protocol\nclass Value(Protocol): pass\n";
    for (source, site) in [
        (concat!("from typing import Any\nfrom abc import ABCMeta\n",
            "class Meta(ABCMeta):\n    def __or__(cls, other): return Any\n",
            "class Value(metaclass=Meta): pass\n"), "Value | int"),
        (concat!("from typing import Any\nfrom enum import Enum, EnumType\n",
            "class Meta(EnumType):\n    def __getitem__(cls, key): return Any\n",
            "class Value(Enum, metaclass=Meta): pass\n"), "Value[int]"),
        ("from enum import Enum\nclass Value(Enum): pass\n", "Value[int]"),
        ("from abc import ABC\nclass Value(ABC):\n    def __class_getitem__(cls, key): return Any\n", "Value[int]"),
        ("from typing_extensions import Protocol\nclass Value(Protocol): pass\n", "Value"),
        ("from pydantic import BaseModel\nclass Value(BaseModel): pass\n", "Value"),
    ] {
        assert!(annotation_held("3.11.0", source, site, &[]), "{source}");
    }
    for (source, path, text) in [
        (abc, "src/abc.py", "class ABC: pass\n"),
        (
            abc,
            "src/app/change.py",
            "import sys\nsys.modules['abc'] = fake\n",
        ),
        (
            abc,
            "src/app/change.py",
            "import abc\nvars(abc)[key] = replacement\n",
        ),
        (
            abc,
            "src/app/change.py",
            "import abc\nabc.ABC = replacement\n",
        ),
        (protocol, "src/typing.py", "class Protocol: pass\n"),
        (
            protocol,
            "src/app/change.py",
            "import typing\ntyping.Protocol = replacement\n",
        ),
    ] {
        assert!(
            annotation_held("3.11.0", source, "Value | int", &[(path, text)]),
            "{path}: {text}"
        );
    }
}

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
    let table = project(
        &modules,
        &binders,
        &bounds,
        Project::default(),
        &ClassWrites::default(),
        |_, _| true,
    );
    let at = modules.iter().position(|m| m.name == name).unwrap();
    let found = records(
        &modules[at],
        &binders[at],
        &bounds[at],
        None,
        (&mut EvidenceMap::new(), &table, None),
        &shape_names::Names::of(
            (&modules[at].name, &bounds[at]),
            &binders[at],
            &[],
            &Default::default(),
        ),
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
            let mut bases = Vec::new();
            for base in &data.base_declarations {
                assert_eq!(base.candidates_truncated, Some(false));
                bases.extend(base.targets.iter().cloned());
            }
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

fn derived_names(derived: (&str, &str)) -> Vec<String> {
    let modules: Vec<Module> = [BASE, derived].iter().map(|(n, t)| module(n, t)).collect();
    let binders: Vec<Binders> = modules.iter().map(|m| Binders::of(&m.tree)).collect();
    let bounds: Vec<_> = modules.iter().map(|m| Bound::of(&m.tree.body)).collect();
    let table = project(
        &modules,
        &binders,
        &bounds,
        Project::default(),
        &ClassWrites::default(),
        |_, _| true,
    );
    let found = records(
        &modules[1],
        &binders[1],
        &bounds[1],
        None,
        (&mut EvidenceMap::new(), &table, None),
        &shape_names::Names::of(
            (&modules[1].name, &bounds[1]),
            &binders[1],
            &[],
            &Default::default(),
        ),
    );
    found
        .records
        .iter()
        .filter_map(|r| r.payload().fields().qualified_name.map(str::to_owned))
        .collect()
}

#[test]
fn a_class_with_a_base_of_another_module_keeps_written_members() {
    let derived = (
        "app.derived",
        "from app.base import Base\n\n\nclass D(Base):\n    x: int\n\n    def m(self, a: int) -> int:\n        return a\n",
    );
    assert_eq!(derived_names(derived), ["app.derived.D", "app.derived.D.m"]);
}

#[test]
fn a_local_subclass_of_a_class_with_a_foreign_base_keeps_written_members() {
    let derived = (
        "app.derived",
        "from app.base import Base\n\n\nclass Middle(Base):\n    pass\n\n\nclass D(Middle):\n    def m(self, a: int) -> int:\n        return a\n",
    );
    let mut names = derived_names(derived);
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
    for admit_base in [false, true] {
        let table = project(
            &modules,
            &binders,
            &bounds,
            Project::default(),
            &ClassWrites::default(),
            |_, m| admit_base || m.name != "app.base",
        );
        assert_eq!(table.class("app.base", "Base").is_some(), admit_base);
    }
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
