// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeSet;

use archkeel_facts::ConstructFact;

use crate::survey::support::Construct;
use crate::survey::targets::tests::surveyed;

#[test]
fn annotation_bindings_need_evidence_for_each_leaf() {
    for (definition, hidden) in [
        ("class Item: pass\n", false),
        (
            "from dataclasses import dataclass as data\n@data(frozen=True)\nclass Item: pass\n",
            true,
        ),
        (
            "from app.other import dataclass\n@dataclass\nclass Item: pass\n",
            true,
        ),
        (
            "from typing import Any\n@(lambda cls: Any)\nclass Item: pass\n",
            true,
        ),
        ("from typing import Any as Item\n", true),
        ("class Item: pass\nItem = replacement()\n", true),
    ] {
        let files = [
            ("src/app/__init__.py", ""),
            ("src/app/types.py", definition),
            ("src/app/page.py", concat!(
                "from app.types import Item as Entry\n",
                "from collections.abc import Callable, Mapping\n",
                "from typing import Annotated as A, Optional\n",
                "class Page:\n",
                "    items: Mapping[str, list['Entry | None']]\n",
                "    def f(self, x: 'Page', /, *, cb: Callable[[int], Optional[Entry]]) -> A['Page', 'Any']:\n",
                "        local: tuple[Entry, ...]\n",
                "        error: ValueError | OSError\n",
            )),
        ];
        assert_eq!(
            hidden_in(&files, "app.page").contains("any_annotation"),
            hidden,
            "{definition}"
        );
    }
}

#[test]
fn annotation_operators_need_plain_classes_at_the_use_site() {
    let meta = concat!(
        "class Meta(type):\n",
        "    def __or__(cls, other): return Any\n",
        "    def __ror__(cls, other): return Any\n",
        "    def __getitem__(cls, key): return Any\n",
        "class Container(metaclass=Meta): pass\n",
    );
    for annotation in [
        "Container | int",
        "Container | None",
        "Union[Container] | int",
        "int | Container",
        "Container[int]",
    ] {
        assert_annotation_hold(meta, annotation, true);
    }
    for (hook, annotation) in [
        ("__class_getitem__", "Container[int]"),
        ("__or__", "Container | int"),
        ("__ror__", "int | Container"),
    ] {
        let definition = format!("class Container:\n    def {hook}(cls, key): return Any");
        assert_annotation_hold(&definition, annotation, true);
    }
    for definition in [
        "class Container:\n    __getitem__ = lambda self, key: Any",
        "def replace(cls): return Any\n@final(replace)\nclass Container: pass",
        "Container = NewType('Container', list[Any])",
        "Container = TypeVar('Container', bound=list[Any])",
        "class Container(missing): pass",
        "class Container(factory()): pass",
        "class Container(flag=True): pass",
        "class Base: pass\nclass Base: pass\nclass Container(Base): pass",
        "class Base(Container): pass\nclass Container(Base): pass",
    ] {
        assert_annotation_hold(definition, "Container", true);
    }
    assert_annotation_hold(
        "class Container: pass\nContainer.__class_getitem__ = lambda key: Any",
        "Container",
        false,
    );
}

fn assert_annotation_hold(definition: &str, annotation: &str, expected: bool) {
    let provider = format!("from typing import Any, final, NewType, TypeVar\n{definition}\n");
    let page =
        format!("from typing import Union\nfrom app.types import Container\nx: {annotation}\n");
    let files = [
        ("src/app/__init__.py", ""),
        ("src/app/types.py", &provider),
        ("src/app/page.py", &page),
    ];
    let held = hidden_in(&files, "app.page").contains("any_annotation");
    assert_eq!(held, expected, "{definition}: {annotation}");
}

#[test]
fn annotation_bases_need_evidence_across_modules() {
    for (base, hidden) in [
        ("class Base(object): pass", false),
        ("class Base(ValueError): pass", false),
        ("class Base(unknown): pass", true),
        ("class M(type): pass\nclass Base(metaclass=M): pass", true),
        ("class Base:\n    __class_getitem__ = lambda key: Any", true),
        ("@replace\nclass Base: pass", true),
    ] {
        let page = concat!(
            "from app.types import Base as Parent\n",
            "class Middle(Parent): pass\nclass Container(Middle): pass\n",
            "x: Container | int\ny: int | Container\nz: 'Container[int]'\n",
        );
        let files = [
            ("src/app/__init__.py", ""),
            ("src/app/types.py", base),
            ("src/app/page.py", page),
        ];
        let held = hidden_in(&files, "app.page").contains("any_annotation");
        assert_eq!(held, hidden, "{base}");
    }
}

#[test]
fn annotation_spelling_does_not_prove_a_library_binding() {
    for page in [
        "from wsgiref.types import WSGIEnvironment\nx: WSGIEnvironment\n",
        "import decimal\nfrom typing import Any\ndecimal.Decimal = Any\nx: decimal.Decimal\n",
    ] {
        assert!(hidden_in(&[("src/app/page.py", page)], "app.page").contains("any_annotation"));
    }
    let decorator = "from typing import Any\ndef dataclass(cls): return Any\n";
    let types = "from pydantic.dataclasses import dataclass\n@dataclass\nclass Value: pass\n";
    for package in [false, true] {
        let mut files = vec![
            ("src/pydantic/dataclasses.py", decorator),
            ("src/app/__init__.py", ""),
            ("src/app/types.py", types),
            ("src/app/page.py", "from app.types import Value\nx: Value\n"),
        ];
        if package {
            files.push(("src/pydantic/__init__.py", ""));
        }
        assert!(hidden_in(&files, "app.page").contains("any_annotation"));
    }
}

#[test]
fn annotation_alias_values_and_signatures_keep_their_owners() {
    use archkeel_facts::sections::SignalFact;
    let found = surveyed(&[(
        "src/app/page.py",
        concat!(
            "from typing import Any as O, TypeAlias as TA, Annotated as A\n",
            "Alias: TA = list['O']\n",
            "Quoted: 'TA' = tuple[O, ...]\n",
            "type Other = dict[str, O]\n",
            "class C:\n",
            "    field: O\n",
            "    def f(self, x: O, /, *args: O, y: O, **kw: O) -> 'A[O, \"Any\"]':\n",
            "        local: O | None\n",
        ),
    )]);
    let mut owners: Vec<_> = found
        .signals
        .iter()
        .filter_map(|row| match row.payload() {
            SignalFact::AnyAnnotation(data) => Some(data.owner.as_str()),
            _ => None,
        })
        .collect();
    owners.sort_unstable();
    assert_eq!(
        owners,
        [
            "app.page",
            "app.page",
            "app.page",
            "app.page.C",
            "app.page.C.f",
            "app.page.C.f",
            "app.page.C.f:args",
            "app.page.C.f:kw",
            "app.page.C.f:x",
            "app.page.C.f:y"
        ]
    );
}

#[test]
fn annotation_alias_uses_require_a_checked_definition() {
    for (definition, hidden) in [
        ("Rows: TA = list[str]", false),
        ("type Rows = tuple[int, ...]", false),
        ("Rows: TA = list[unknown]", true),
        ("type Rows = type(1)", true),
        ("Rows: TA = list[str]\nRows = opaque()", true),
    ] {
        let source = format!("from typing import TypeAlias as TA\n{definition}\nx: Rows\n");
        assert_eq!(
            hidden_in(&[("src/app/page.py", &source)], "app.page").contains("any_annotation"),
            hidden,
            "{definition}"
        );
    }
}

#[test]
fn annotation_class_names_need_an_unambiguous_namespace() {
    for source in [
        "class __doc__: pass\nclass C:\n    'typing.Any'\n    x: __doc__\n",
        "class _C__x: pass\nclass C:\n    __x = 'typing.Any'\n    x: _C__x\n",
        "from typing import Annotated as A\nA = other\nx: A[int, 'Any']\n",
        "from app.missing import Entry\nx: Entry\n",
    ] {
        assert!(
            hidden_in(&[("src/app/page.py", source)], "app.page").contains("any_annotation"),
            "{source}"
        );
    }
}

#[test]
fn annotation_type_parameters_do_not_hide_unrelated_imports() {
    use archkeel_facts::sections::SignalFact;
    let files = [(
        "src/app/page.py",
        concat!(
            "from typing import Any\n",
            "type Pair[T] = tuple[T, Any]\n",
            "class Box[T: Any]:\n",
            "    value: T\n",
            "def f[T = Any](x: T) -> T: return x\n",
        ),
    )];
    let found = surveyed(&files);
    assert_eq!(
        found
            .signals
            .iter()
            .filter(|row| matches!(row.payload(), SignalFact::AnyAnnotation(_)))
            .count(),
        3
    );
    assert!(!hidden_in(&files, "app.page").contains("any_annotation"));
    let shadowed = surveyed(&[(
        "src/app/page.py",
        "from typing import Any\ntype Pair[Any] = tuple[Any, int]\n",
    )]);
    assert!(shadowed.signals.is_empty());
}

#[test]
fn annotation_computations_cannot_prove_absence() {
    for expr in [
        "type(1)",
        "'(int := str)'",
        "(int := str)",
        "int if True else str",
        "'list['",
        "int.__class__",
        "f'int'",
    ] {
        let source = format!("x: {expr}\n");
        assert!(
            hidden_in(&[("src/app/page.py", &source)], "app.page").contains("any_annotation"),
            "{expr}"
        );
    }
}

fn hidden_in(files: &[(&str, &str)], module: &str) -> BTreeSet<&'static str> {
    let found = surveyed(files);
    let mut words = BTreeSet::new();
    for record in &found.constructs {
        let ConstructFact::UnseenForm(data) = record.payload() else {
            continue;
        };
        if data.owner == module {
            let known = Construct::ALL
                .iter()
                .find(|c| c.word() == data.construct)
                .unwrap();
            words.insert(known.word());
        }
    }
    words
}

#[test]
fn chained_and_destructured_aliases_expose_construct_callables_to_importers() {
    let init = ("src/app/__init__.py", "");
    for (helper, importer, expected) in [
        (
            "unused = hidden = hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused = hidden = hasattr\n",
            "from app.helper import unused\nvalue = unused(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused = hidden = __import__\n",
            "from app.helper import hidden\nvalue = hidden('os')\n",
            "dynamic_import",
        ),
        (
            "a = b = getattr\nc = d = a\n",
            "from app.helper import d\nvalue = d(item, 'x')\n",
            "getattr",
        ),
        (
            "obj.attr = hidden = hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused, hidden = 1, hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "[first, *rest, last] = [getattr, 1, 2, hasattr]\n",
            "from app.helper import last\nvalue = last(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused = (hidden, other) = (hasattr, 1)\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "a, b = (c := hasattr), c\n",
            "from app.helper import b\nvalue = b(item, 'x')\n",
            "hasattr",
        ),
        (
            "from builtins import hasattr as h\nunused = hidden = h\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "import builtins as b\nunused = hidden = b.hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused = (hidden := hasattr)\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "[a, b] = [*prefix, hasattr]\n",
            "from app.helper import b\nvalue = b(item, 'x')\n",
            "hasattr",
        ),
        (
            "[a, b, c] = [*prefix, hasattr]\n",
            "from app.helper import c\nvalue = c(item, 'x')\n",
            "hasattr",
        ),
        (
            "[a, b, c] = [*prefix, hasattr, 1]\n",
            "from app.helper import a\nvalue = a(item, 'x')\n",
            "hasattr",
        ),
        (
            "[clean, b, c] = [1, *prefix, hasattr]\n",
            "from app.helper import c\nvalue = c(item, 'x')\n",
            "hasattr",
        ),
        (
            "[a, *mid, b] = [1, hasattr, *rest]\n",
            "from app.helper import b\nvalue = b(item, 'x')\n",
            "hasattr",
        ),
    ] {
        let files = [
            init,
            ("src/app/helper.py", helper),
            ("src/app/page.py", importer),
        ];
        assert!(
            hidden_in(&files, "app.page").contains(expected),
            "helper={helper:?} importer={importer:?} got={:?}",
            hidden_in(&files, "app.page")
        );
    }
}

#[test]
fn unrelated_shadowed_or_scoped_assignments_do_not_expose_constructs() {
    let init = ("src/app/__init__.py", "");
    for (helper, importer) in [
        (
            "def clean(obj, name):\n    return False\nunused = hidden = clean\n",
            "from app.helper import hidden, unused\nvalue = hidden(item, 'x')\n",
        ),
        (
            "a = b = 'hasattr'\nc = d = 1\n",
            "from app.helper import b, d\n",
        ),
        (
            "def hasattr(obj, name):\n    return False\nunused = hidden = hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
        ),
        (
            "def make():\n    unused = hidden = hasattr\n    return hidden\n",
            "from app.helper import make\n",
        ),
        (
            "f = lambda: (hidden := hasattr)\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
        ),
        (
            "[clean, b, c] = [1, *prefix, hasattr]\n",
            "from app.helper import clean\nvalue = clean(item, 'x')\n",
        ),
        (
            "[a, b] = [*prefix, clean_fn]\n",
            "from app.helper import a, b\n",
        ),
    ] {
        let files = [
            init,
            ("src/app/helper.py", helper),
            ("src/app/page.py", importer),
        ];
        assert!(
            hidden_in(&files, "app.page").is_empty(),
            "helper={helper:?} importer={importer:?} got={:?}",
            hidden_in(&files, "app.page")
        );
    }
}

#[test]
fn calls_keep_the_written_alias_owner_and_site() {
    use archkeel_facts::vocab::Signal;
    use archkeel_facts::{CommonData, FactData};

    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        (
            "src/app/m.py",
            concat!(
                "from typing import cast as narrow\n",
                "from importlib import import_module as load\n",
                "def f(x):\n",
                "    narrow(int, x)\n",
                "    load(x)\n",
                "    setattr(x, '__dict__', {})\n",
            ),
        ),
    ]);
    assert_eq!(found.signals.len(), 2);
    for (name, signal, line) in [
        ("narrow", Signal::CastCall, 4),
        ("load", Signal::DynamicImport, 5),
    ] {
        let row = found
            .signals
            .iter()
            .find(|r| r.payload().wire_kind() == signal.as_str())
            .unwrap();
        let data = row.payload().data();
        assert_eq!(data.signal, signal);
        assert_eq!(data.expression.as_deref(), Some(name));
        assert_eq!(data.owner, "app.m.f");
        assert!(found
            .evidence
            .iter()
            .any(|e| e.id == row.evidence_ids[0] && e.line == line && e.column == 4));
    }
    for (tag, col) in [("dunder_dict", 15), ("setattr", 4)] {
        let row = found
            .constructs
            .iter()
            .find(|row| row.title == format!("app.m.f uses {tag}"))
            .unwrap();
        assert!(found
            .evidence
            .iter()
            .any(|e| e.id == row.evidence_ids[0] && e.line == 6 && e.column == col));
    }
}
