// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::annotation_held;

#[test]
fn unpacked_receivers_and_replaced_typing_helpers_keep_the_hold() {
    let enumeration = "from enum import Enum\nclass Value(Enum): A = 1";
    for assignment in [
        "(Meta := EnumType)",
        "for Meta in [EnumType]: pass",
        "match EnumType:\n    case Meta: pass",
        "class Provider:\n    def __getitem__(self, k): return EnumType\nMeta = Provider()[0]",
        "class Provider:\n    def __new__(cls): return EnumType\nMeta = Provider()",
        "def provider(): return EnumType\nMeta = provider()",
        "Meta = (Alias := EnumType)",
        "Meta, = (EnumType,)",
        "items = []\nalias = items\nalias += [EnumType]\nMeta = items[0]",
        "def provider(): yield EnumType\nfor Meta in provider(): pass",
        "[[Meta]] = [(EnumType,)]",
        "pair = (EnumType, int)\nMeta, *_ = pair",
    ] {
        let change = format!("from typing import Any\nfrom enum import EnumType\n{assignment}\nMeta.__or__ = lambda cls, other: Any");
        assert!(
            annotation_held(
                "3.12.0",
                enumeration,
                "Value | None",
                &[("src/app/change.py", &change)]
            ),
            "{assignment}"
        );
    }
    for alias in ["Annotated[int, 'tag']", "Callable[[int], str]"] {
        let source = format!("from typing import Annotated, Callable\nValue = {alias}");
        for change in [
            "import typing\ntyping._type_check = lambda *a, **k: typing.Any",
            "import typing as t\nsetattr(t, '_type_convert', lambda *a: t.Any)",
            "from typing import _type_check as check\ncheck.custom = True",
        ] {
            assert!(
                annotation_held("3.12.0", &source, "Value", &[("src/app/change.py", change)]),
                "{alias}: {change}"
            );
        }
    }
}

#[test]
fn any_write_to_a_standard_dependency_blocks_its_proof_across_files() {
    let enumeration = "from enum import Enum\nclass Value(Enum): A = 1";
    let variable = "from typing import TypeVar\nValue = TypeVar('Value')";
    for (provider, change) in [
        (enumeration, "from enum import EnumType\n[setattr(Meta, '__or__', lambda *args: Any) for Meta in [EnumType]]"),
        (enumeration, "from enum import EnumType\nEnumType.__or__ = lambda cls, other: Any"),
        (variable, "from typing import TypeVar\nTypeVar.__new__ = lambda cls, *args, **kwargs: Any"),
        (enumeration, "import enum as e\ne.EnumType.__ror__ = lambda cls, other: Any"),
        (enumeration, "from enum import EnumType as Meta\nsetattr(Meta, 'custom', 1)"),
        (variable, "from typing import TypeVar as T\nAlias = T\ndel Alias.__new__"),
        (variable, "import typing as t\ndelattr(t.TypeVar, 'custom')"),
        (variable, "from builtins import setattr as put\nfrom typing import TypeVar as T\nput(T, 'custom', 1)"),
        (enumeration, "from enum import EnumMeta as M\nother = M\nother.custom = 1"),
    ] {
        let change = format!("from typing import Any\n{change}");
        assert!(annotation_held("3.11.0",provider,"Value | None",&[("src/app/change.py",&change)]),"{change}");
    }
    assert!(!annotation_held(
        "3.11.0",
        variable,
        "Value",
        &[(
            "src/app/change.py",
            "class Other: pass\nOther.__new__ = factory"
        )]
    ));
}

#[test]
fn a_call_can_change_an_enum_dependency_through_its_parameter() {
    for argument in ["Meta", "meta=Meta", "*(Meta,)", "e.EnumType", "Alias"] {
        let change = format!("import enum as e\nfrom enum import EnumType as Meta\nfrom typing import Any\nAlias = Meta\ndef change(meta): meta.__or__ = lambda cls, other: Any\nchange({argument})");
        assert!(
            annotation_held(
                "3.12.0",
                "from enum import Enum\nclass Value(Enum): A = 1",
                "Value | None",
                &[("src/app/change.py", &change)]
            ),
            "{argument}"
        );
    }
}

#[test]
fn typing_unions_require_intact_dispatch() {
    let change =
        "from typing import _SpecialForm, Any\n_SpecialForm.__getitem__ = lambda self, args: Any";
    for alias in [
        "Callable[[str], int]",
        "Literal[1]",
        "Annotated[int, 'tag']",
        "TypeVar('Value')",
    ] {
        let source =
            format!("from typing import TypeVar, Callable, Literal, Annotated\nValue = {alias}");
        assert!(
            !annotation_held("3.12.0", &source, "Value | None", &[]),
            "{alias}"
        );
        assert!(
            annotation_held(
                "3.12.0",
                &source,
                "Value | None",
                &[("src/app/change.py", change)]
            ),
            "{alias}"
        );
    }
}

#[test]
fn parameter_defaults_expose_the_same_dependency_as_arguments() {
    let change = "from enum import EnumType\nfrom typing import Any\ndef change(meta=EnumType): meta.__or__ = lambda cls, other: Any\nchange()";
    assert!(annotation_held(
        "3.12.0",
        "from enum import Enum\nclass Value(Enum): A = 1",
        "Value | None",
        &[("src/app/change.py", change)]
    ));
}

#[test]
fn replacing_a_leaf_metaclass_invalidates_its_union() {
    let source = "from typing import Any\nfrom enum import Enum, EnumType\nclass Meta(EnumType):\n    def __or__(cls, other): return Any\nclass Value(Enum): A = 1\nValue.__class__ = Meta";
    assert!(annotation_held("3.11.0", source, "Value | None", &[]));
}

#[test]
fn a_replaced_inherited_constructor_invalidates_the_alias() {
    let source = "from typing import Annotated\nValue = Annotated[int, 'tag']";
    let change = "from typing import _BaseGenericAlias, Any\n_BaseGenericAlias.__new__ = staticmethod(lambda cls, *a, **kw: Any)";
    assert!(annotation_held(
        "3.11.0",
        source,
        "Value",
        &[("src/app/change.py", change)]
    ));
}

#[test]
fn enum_member_creation_can_change_union_dispatch() {
    let source = "from enum import Enum\nfrom typing import Any\nclass Value(Enum):\n    A = 1\n    def __init__(self, value): self.__class__.__class__.__or__ = lambda cls, other: Any";
    assert!(annotation_held("3.11.0", source, "Value | None", &[]));
}

#[test]
fn the_result_of_an_assignment_expression_is_the_same_receiver() {
    let source = "from enum import Enum, EnumType\nfrom typing import Any\n(Meta := EnumType).__or__ = lambda cls, other: Any\nclass Value(Enum): A = 1";
    assert!(annotation_held("3.11.0", source, "Value | None", &[]));
}

#[test]
fn indirect_writes_reach_the_module_that_supplied_the_object() {
    for (definition, write) in [
        ("from typing import Literal\nValue = Literal[1]", "from typing import Literal\nLiteral.__class__.__getitem__ = lambda *args: Any"),
        ("from typing import TypeVar\nValue = TypeVar('Value')", "from typing import TypeVar\nTypeVar.__or__.__code__ = (lambda self, other: Any).__code__"),
        ("from enum import Enum\nclass Value(Enum): A = 1", "from enum import EnumType\nmetas = {'meta': EnumType}\nmetas['meta'].__or__ = lambda cls, other: Any"),
        ("from enum import Enum\nclass Value(Enum): A = 1", "from enum import EnumType\nclass Holder: pass\nsetattr(Holder, 'meta', EnumType)\nHolder.meta.__or__ = lambda cls, other: Any"),
    ] {
        let change = format!("from typing import Any\n{write}");
        assert!(annotation_held("3.11.0", definition, "Value | None", &[("src/app/change.py", &change)]), "{write}");
    }
}

#[test]
fn an_unrelated_import_does_not_change_the_factory() {
    let source = "from dataclasses import dataclass\n@dataclass\nclass Value: pass";
    let other = "from dataclasses import astuple\nimport abc\nabc.ABC = replacement";
    assert!(!annotation_held(
        "3.11.0",
        source,
        "Value",
        &[("src/app/change.py", other)]
    ));
}

#[test]
fn implicit_dispatch_can_pass_a_dependency_to_either_operand() {
    assert!(!annotation_held(
        "3.11.0",
        "Value = tuple[int, str]",
        "Value | int",
        &[]
    ));
    let source = "from enum import Enum\nclass Value(Enum): A = 1";
    for (method, expression) in [
        ("__ror__", "EnumType | Change()"),
        ("__or__", "Change() | EnumType"),
        ("__radd__", "EnumType + Change()"),
        ("__ror__", "other = Change()\nEnumType |= other"),
    ] {
        let change = format!("from enum import EnumType\nfrom typing import Any\nclass Change:\n    def {method}(self, meta): meta.__or__ = lambda cls, other: Any\n{expression}");
        assert!(
            annotation_held(
                "3.11.0",
                source,
                "Value | None",
                &[("src/app/change.py", &change)]
            ),
            "{expression}"
        );
    }
}

#[test]
fn mapping_and_annotations_share_the_scan_evidence() {
    use crate::survey::{binders::Binders, class_writes::ClassWrites, imports};
    for (usage, intact) in [
        ("m: Table[str, int]\nTable.get(m, 1)", true),
        ("isinstance(m, Table)", true),
        ("def read(self): field = self.Mapping", true),
        ("import collections.abc as abc\nsend(abc.Mapping)", false),
        ("Table.get = other", false),
        ("del Table.get", false),
        ("def f(): return Table", false),
        ("notify(Table)", false),
        ("alias = Table", false),
        (
            "from builtins import setattr as put\nput(Table, 'get', other)",
            false,
        ),
        ("def f(x): x.__custom__ = 1", false),
        ("def f(x): delattr(x, '__custom__')", false),
    ] {
        let modules = [super::module(
            "app.use",
            &format!("from collections.abc import Mapping as Table\n{usage}"),
        )];
        let binders = [Binders::of(&modules[0].tree)];
        let (records, _) = imports::collect(&modules, &binders, "app", &mut Default::default());
        let guards = [crate::survey::guard::Guard::of(
            &modules[0].tree,
            &binders[0],
        )];
        let scan = |complete| {
            ClassWrites::scan(
                modules.iter().zip(&binders).zip(&guards),
                records.iter(),
                complete,
            )
        };
        assert_eq!(scan(true).intact("Mapping"), intact, "{usage}");
        assert!(!scan(false).intact("Mapping"));
    }
}

#[test]
fn library_objects_must_not_escape_even_without_a_visible_write() {
    let source = "from enum import Enum\nclass Value(Enum): A = 1";
    for expr in [
        "def change(meta): meta.__or__ = lambda cls, other: Any\nchange(Meta)",
        "change(Meta)",
        "def get(): return Meta",
        "saved = [Meta]",
        "saved = lambda arg=Meta: arg",
        "saved = Meta",
        "vars(Meta)",
        "saved = Meta.__dict__",
        "def inspect(x: change(Meta)): pass",
        "isinstance = change\nisinstance(x, Meta)",
        "import enum as e\nchange(e.EnumType)",
        "import enum as e\nsaved = e.EnumType",
        "import builtins\nbuiltins.isinstance = change\nisinstance(x, Meta)",
        "def change(x): x.__or__ = replacement",
        "def change(x): setattr(x, '__getitem__', replacement)",
    ] {
        let change = format!("from typing import Any\nfrom enum import EnumType as Meta\n{expr}");
        assert!(
            annotation_held(
                "3.12.0",
                source,
                "Value | None",
                &[("src/app/change.py", &change)]
            ),
            "{expr}"
        );
    }
    let safe = "from enum import EnumType as Meta\nclass Derived(Meta): pass\nx: Meta\nx = Meta('A', (), {})\ny = Meta.__name__\nz = Meta['member']\nisinstance(x, Meta)\nissubclass(Derived, Meta)";
    assert!(!annotation_held(
        "3.12.0",
        source,
        "Value | None",
        &[("src/app/change.py", safe)]
    ));
}

#[test]
fn implicit_type_checks_and_subscriptions_can_expose_imported_objects() {
    let source = "from typing import Annotated\nValue = Annotated[int, 'tag']";
    for (usage, held) in [
        ("isinstance(value, Check)", false),
        ("issubclass(Other, Check)", false),
        ("receiver['literal']", false),
        ("isinstance(lib, Check)", true),
        ("issubclass(lib, Check)", true),
        ("receiver[lib]", true),
        ("class Wrapped(lib, metaclass=replace): pass", true),
        ("class Wrapped(lib, receiver): pass", true),
        ("class Wrapped(receiver, lib): pass", true),
        ("receiver[1, lib]", true),
        ("def use(x: receiver[lib]): pass", true),
    ] {
        let change = format!("import typing as lib\nfrom external import Check, receiver\n{usage}");
        assert_eq!(
            annotation_held("3.12.0", source, "Value", &[("src/app/change.py", &change)]),
            held,
            "{usage}"
        );
    }
}
