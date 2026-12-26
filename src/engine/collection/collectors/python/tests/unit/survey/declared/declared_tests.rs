// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the declarations of AD-518. The plants of the hard forms against release 4.0.1 are in
// `tests/test_cli_python_symbols.py`; these tests pin the forms that need Python 3.12 and the
// facts that the model reads.

use archkeel_facts::vocab::{ClassKind, InventoryStatus, MethodKind, Status};
use archkeel_facts::{CallFact, FactData, SymbolFact};

use super::*;
use crate::survey::binders::Binders;

fn declared(text: &str, minor: u32) -> Vec<Record<SymbolFact>> {
    let module = crate::test_module(text, minor);
    let binders = Binders::of(&module.tree);
    records(
        &module,
        &binders,
        &Bound::of(&module.tree.body),
        None,
        (&mut EvidenceMap::new(), &Project::default(), None),
    )
    .records
}

fn class(found: &[Record<SymbolFact>]) -> &ClassData {
    found
        .iter()
        .find_map(|r| match r.payload() {
            SymbolFact::Class(data) => Some(data),
            _ => None,
        })
        .expect("missing class")
}

fn names(found: &[Record<SymbolFact>]) -> Vec<String> {
    let mut all: Vec<String> = found
        .iter()
        .filter_map(|record| record.payload().fields().qualified_name.map(str::to_owned))
        .collect();
    all.sort();
    all
}

#[test]
fn a_type_statement_binds_its_name_and_the_function_is_not_written() {
    let found = declared("def f():\n    pass\n\n\ntype f = int\n", 12);
    assert!(names(&found).is_empty(), "{:?}", names(&found));
}

#[test]
fn a_class_with_type_parameters_keeps_its_written_members() {
    let found = declared("class A[T]:\n    def m(self):\n        pass\n", 12);
    assert_eq!(names(&found), ["app.probe.A", "app.probe.A.m"]);
    assert!(found.iter().any(
        |record| matches!(record.payload(), SymbolFact::Class(data) if data.class_kind.is_none())
    ));
}

#[test]
fn each_written_class_has_a_record_and_only_a_sole_binder_is_unique() {
    let cases = [
        ("class A: pass\n", vec![true]),
        ("class A(metaclass=M): pass\n", vec![false]),
        ("if x:\n    class A: pass\n", vec![false]),
        (
            "if x:\n    class A: pass\nelse:\n    class A: pass\n",
            vec![false; 2],
        ),
        ("class A: pass\nA = 0\n", vec![false]),
        ("from b import *\nclass A: pass\n", vec![false]),
        ("def f():\n    class A: pass\n", vec![]),
    ];
    for (text, expected) in cases {
        let unique: Vec<bool> = declared(text, 12)
            .iter()
            .filter_map(|record| match record.payload() {
                SymbolFact::Class(data) => Some(data.source_binding_unique),
                _ => None,
            })
            .collect();
        assert_eq!(unique, expected, "{text}");
    }
}

#[test]
fn a_class_without_a_sole_binder_proves_no_base() {
    let text = "if x:\n    class A: pass\nelse:\n    class A: pass\nclass B(A): pass\n";
    let found = declared(text, 12);
    assert!(
        found
            .iter()
            .any(|record| matches!(record.payload(), SymbolFact::Class(data)
            if data.name == "B" && data.class_kind.is_none() && data.base_declarations.is_empty()))
    );
}

#[test]
fn a_function_with_type_parameters_is_written_with_its_signature_text() {
    let found = declared("def f[T](a: T) -> T:\n    return a\n", 12);
    assert_eq!(names(&found), ["app.probe.f"]);
}

#[test]
fn each_record_names_its_parent_and_its_kind() {
    let text = "from enum import Enum\n\n\nclass A:\n    x: int = 1\n    class B:\n        pass\n\n    @staticmethod\n    def s():\n        pass\n\n\nclass E(Enum):\n    R = 1\n";
    let found = declared(text, 11);
    assert_eq!(
        names(&found),
        [
            "app.probe.A",
            "app.probe.A.B",
            "app.probe.A.s",
            "app.probe.E"
        ]
    );
    for record in &found {
        match record.payload() {
            SymbolFact::Class(data) if data.name == "E" => {
                assert_eq!(data.class_kind, Some(ClassKind::Enum));
                assert_eq!(data.enum_members, Some(vec!["R".to_owned()]));
            }
            SymbolFact::Class(data) if data.name == "A" => {
                assert_eq!(data.class_kind, Some(ClassKind::Class));
                assert_eq!(data.attribute_declarations.len(), 1);
            }
            SymbolFact::Class(data) => assert_eq!(data.parent.as_deref(), Some("app.probe.A")),
            SymbolFact::Method(data) => {
                assert_eq!(data.method_kind, Some(MethodKind::Static));
                assert_eq!(data.parent.as_deref(), Some("app.probe.A"));
            }
            other => assert!(matches!(other, SymbolFact::Function(_)), "{other:?}"),
        }
    }
}

#[test]
fn a_member_list_is_never_stated_complete() {
    let found = declared("class A:\n    x = 1\n    def m(self): pass\n", 11);
    let data = class(&found);
    assert_eq!(data.member_inventories.len(), 2);
    assert!(data
        .member_inventories
        .iter()
        .all(|item| item.status == InventoryStatus::Partial && item.reason.is_some()));
}

#[test]
fn class_and_receiver_writes_keep_written_members() {
    let open = declared("class A:\n    x = 1\n\n\nA.y = 2\n", 11);
    assert_eq!(names(&open), ["app.probe.A"]);
    let own = declared(
        "class A:\n    x = 1\n\n    def m(self):\n        self.y = 2\n",
        11,
    );
    assert_eq!(names(&own), ["app.probe.A", "app.probe.A.m"]);
}

#[test]
fn each_function_keeps_its_written_signature() {
    let found = declared(
        concat!(
            "def f(a: list[int]) -> int:\n    pass\n\n\ndef g(a: int = None) -> None:\n    pass\n\n\n",
            "def h(a: int = None, b: 'x.y' = True) -> a.b:\n    pass\n"
        ),
        11,
    );
    assert_eq!(names(&found), ["app.probe.f", "app.probe.g", "app.probe.h"]);
    let mut complete: Vec<(String, Option<bool>)> = found
        .iter()
        .filter_map(|record| match record.payload() {
            SymbolFact::Function(data) => Some((data.name.clone(), data.signature_complete)),
            _ => None,
        })
        .collect();
    complete.sort();
    assert_eq!(
        complete,
        [
            ("f".to_owned(), Some(true)),
            ("g".to_owned(), Some(true)),
            ("h".to_owned(), Some(true))
        ]
    );
    let plain = declared(
        "def h(a: int = None, b: x.y = True) -> a.b:\n    pass\n",
        11,
    );
    assert_eq!(names(&plain), ["app.probe.h"]);
}

const M: &str = "\n    def m(self):\n        pass\n";

#[test]
fn a_class_that_escapes_keeps_written_members() {
    let called = declared(&format!("class A:{M}\n\nA()\nA.m\n"), 11);
    assert_eq!(names(&called), ["app.probe.A", "app.probe.A.m"]);
    let kept = declared(
        &format!("class A:{M}\n\ndef f(a: A) -> A:\n    return A()\n"),
        11,
    );
    assert_eq!(
        names(&kept),
        ["app.probe.A", "app.probe.A.m", "app.probe.f"]
    );
    let passed = declared(&format!("class A:{M}\n\nprint(A)\n"), 11);
    assert_eq!(names(&passed), ["app.probe.A", "app.probe.A.m"]);
}

#[test]
fn writes_through_a_base_keep_written_members() {
    let metaclass = declared(
        &format!("class M(type):\n    def f(self):\n        self.y = 1\n\n\nclass A:{M}"),
        11,
    );
    assert_eq!(
        names(&metaclass),
        [
            "app.probe.A",
            "app.probe.A.m",
            "app.probe.M",
            "app.probe.M.f"
        ]
    );
    let hook = declared(
        &format!("class A:{M}\n    def __init_subclass__(self):\n        self.y = 1\n"),
        11,
    );
    assert_eq!(
        names(&hook),
        [
            "app.probe.A",
            "app.probe.A.__init_subclass__",
            "app.probe.A.m"
        ]
    );
    let setter = declared(&format!("class A:{M}\n\ntype.__setattr__(A, 'm', 2)\n"), 11);
    assert_eq!(names(&setter), ["app.probe.A", "app.probe.A.m"]);
}

#[test]
fn a_bare_annotation_is_a_declaration_but_mangled_names_and_aliases_are_not() {
    let found = declared(
        "class A:\n    __x = 1\n    y: int\n    z = print\n    def __w(self):\n        pass\n",
        11,
    );
    let data = class(&found);
    assert_eq!(names(&found), ["app.probe.A"]);
    // AD-748 treats the bare annotation as a structural declaration.
    assert_eq!(data.attribute_declarations.len(), 1);
    assert_eq!(data.attribute_declarations[0].name, "y");
    for extra in [
        "S = 1.0",
        "def _missing_(): pass",
        "def __init_subclass__(): pass",
        "def _generate_next_value_(): pass",
    ] {
        let source = format!("from enum import Enum\nclass E(Enum):\n    R = 1\n    {extra}\n");
        let alias = declared(&source, 11);
        let data = class(&alias);
        assert!(data.enum_members.is_none() && data.attribute_declarations.is_empty());
    }
}

/// The call and reference sites of a module that needs Python 3.12.
fn sites_of(text: &str) -> found::Sites {
    let module = crate::test_module(text, 12);
    let binders = Binders::of(&module.tree);
    let mut evidence = EvidenceMap::new();
    let mut writes = ClassWrites::default();
    writes.add(&module.tree);
    let found = records(
        &module,
        &binders,
        &Bound::of(&module.tree.body),
        Some((&writes, false)),
        (&mut evidence, &Project::default(), None),
    );
    let none = std::collections::HashSet::new();
    let context = Context::collect(
        (
            std::slice::from_ref(&module),
            std::slice::from_ref(&binders),
        ),
        (std::slice::from_ref(&found), &Project::default()),
        &crate::survey::imports::Collected::default(),
        (&[], &none),
        &writes,
    );
    site_records(
        (&module, &binders),
        &found.sources,
        None,
        &context,
        true,
        &mut evidence,
    )
}

fn resolved(calls: &[Record<CallFact>]) -> usize {
    calls
        .iter()
        .filter(|record| match record.payload() {
            CallFact::Calls(data) => data.status == Status::Resolved,
            _ => false,
        })
        .count()
}

#[test]
fn a_type_parameter_hides_the_module_symbol_in_its_body_and_its_annotations() {
    let hidden = "def helper():\n    pass\n\n\ndef run[helper]():\n    helper()\n";
    let calls = sites_of(hidden).calls;
    assert_eq!((calls.len(), resolved(&calls)), (1, 0));
    let plain = "def helper():\n    pass\n\n\ndef run():\n    helper()\n";
    assert_eq!(resolved(&sites_of(plain).calls), 1);
    let ann = "class U:\n    pass\n\n\ndef build[U]() -> U:\n    pass\n";
    assert_eq!(sites_of(ann).references.len(), 0);
    let free = "class U:\n    pass\n\n\ndef build() -> U:\n    pass\n";
    assert_eq!(sites_of(free).references.len(), 1);
}

#[test]
fn a_nested_function_without_a_module_target_stays_unresolved() {
    let source = "def run():\n    def helper():\n        pass\n    helper()\n";
    let calls = sites_of(source).calls;
    assert!(
        matches!(calls[0].payload(), CallFact::Calls(data) if data.status == Status::Unresolved)
    );
}

#[test]
fn a_decorated_nested_function_stays_unresolved() {
    let source = "def helper():\n    pass\n\n\ndef replace(_):\n    return helper\n\n\ndef run():\n    @replace\n    def helper():\n        pass\n    helper()\n";
    let calls = sites_of(source).calls;
    assert!(
        matches!(calls[0].payload(), CallFact::Calls(data) if data.status == Status::Unresolved)
    );
}

#[test]
fn a_replaced_owner_keeps_the_calls_in_its_written_methods() {
    let source = "def helper(): pass\ndef replace(cls): return int\n@replace\nclass A:\n    def run(self): helper()\n";
    assert_eq!(resolved(&sites_of(source).calls), 1);
}

type SiteRows = Vec<(String, Status, Vec<String>)>;

fn collect_module_sites(source: &str) -> (SiteRows, SiteRows) {
    let sites = sites_of(source);
    let calls = sites
        .calls
        .iter()
        .filter_map(|record| match record.payload() {
            CallFact::Calls(data) => {
                Some((data.expression.clone(), data.status, data.targets.clone()))
            }
            _ => None,
        })
        .collect();
    let attrs = sites
        .references
        .iter()
        .filter_map(|record| match record.payload() {
            archkeel_facts::ReferenceFact::References(data)
                if data.use_ == archkeel_facts::vocab::Use::Attribute =>
            {
                Some((data.expression.clone(), data.status, data.targets.clone()))
            }
            _ => None,
        })
        .collect();
    (calls, attrs)
}

#[test]
fn member_calls_and_attributes_resolve_deterministically_and_keep_unproven_unresolved() {
    let source = "\
class Money:
    cents: int

class Order:
    order_id: str
    def total(self) -> Money:
        return Money()
    @classmethod
    def from_dict(cls, raw: dict) -> Order:
        return cls()

def use_members(order: Order, untyped) -> int:
    built = Order.from_dict({})
    val = built.total().cents
    oid = order.order_id
    bad = untyped.missing
    return val
";
    let (calls, attrs) = collect_module_sites(source);
    assert!(calls.contains(&(
        "Order.from_dict".to_owned(),
        Status::Resolved,
        vec!["app.probe.Order.from_dict".to_owned()]
    )));
    assert!(calls.contains(&(
        "built.total".to_owned(),
        Status::Resolved,
        vec!["app.probe.Order.total".to_owned()]
    )));
    assert!(attrs.contains(&(
        "built.total().cents".to_owned(),
        Status::Resolved,
        vec!["app.probe.Money.cents".to_owned()]
    )));
    assert!(attrs.contains(&(
        "order.order_id".to_owned(),
        Status::Resolved,
        vec!["app.probe.Order.order_id".to_owned()]
    )));
    assert!(attrs.contains(&("untyped.missing".to_owned(), Status::Unresolved, Vec::new())));
}

#[test]
fn staticmethod_and_undeclared_attributes_preserve_soundness() {
    let source = "\
class Order:
    order_id: str
    def total(self) -> int:
        return 1
    @staticmethod
    def check(order: Order) -> int:
        return order.total()
    @staticmethod
    def unannotated(x):
        return x.total()
    def peek(self, order: Order):
        return (self._secret, order._secret, Order._secret)
";
    let (calls, attrs) = collect_module_sites(source);
    assert!(calls.contains(&(
        "order.total".to_owned(),
        Status::Resolved,
        vec!["app.probe.Order.total".to_owned()]
    )));
    assert!(calls.contains(&("x.total".to_owned(), Status::Unresolved, Vec::new())));
    for expr in ["self._secret", "order._secret", "Order._secret"] {
        assert!(attrs.contains(&(expr.to_owned(), Status::Unresolved, Vec::new())));
    }
}

#[test]
fn only_closed_enum_literals_can_prove_a_computed_frozen_set() {
    let source = "from enum import StrEnum\nclass Mode(StrEnum):\n    A = 'a'\n";
    for (provider, expression, expected) in [
        (source, "frozenset({Mode.A})", true),
        (source, "frozenset({Mode.MISSING})", false),
        (source, "frozenset({unknown.A})", false),
        (source, "frozenset({Mode.A, *extra})", false),
        (source, "frozenset({Mode.A}, extra=True)", false),
        ("class Mode:\n    A = 1\n", "frozenset({Mode.A})", false),
        (
            "from enum import Enum\n@wrap\nclass Mode(Enum):\n    A = 1\n",
            "frozenset({Mode.A})",
            false,
        ),
        (
            "from enum import Enum\nclass Mode(Enum):\n    A = make()\n",
            "frozenset({Mode.A})",
            false,
        ),
    ] {
        let found = declared(&format!("{provider}MODES = {expression}\n"), 11);
        let modes = found.iter().find(|r| r.title == "MODES").unwrap();
        assert_eq!(
            matches!(modes.payload(), SymbolFact::StaticConstant(_)),
            expected,
            "{provider}{expression}"
        );
    }
}

#[test]
fn an_enum_that_can_change_before_construction_is_not_constant_evidence() {
    for effect in [
        "type.__setattr__(Mode, 'A', object())",
        "Mode.__hash__ = None",
        "alias = Mode",
        "replace(Mode)",
    ] {
        let source = format!("from enum import Enum\nclass Mode(Enum):\n    A = 'a'\n{effect}\nMODES = frozenset({{Mode.A}})\n");
        let found = declared(&source, 11);
        assert!(
            found
                .iter()
                .any(|r| r.title == "MODES" && matches!(r.payload(), SymbolFact::Binding(_))),
            "{effect}"
        );
    }
}

#[test]
fn module_members_use_typed_returns_and_sole_bindings() {
    use Status::{Resolved, Unresolved};
    let (calls, attrs) = collect_module_sites(
        "class Page:\n    label: str\n    def read(self): pass\ndef acquire() -> Page: ...\n\
         p.read()\np = acquire()\np.read()\nacquire().read()\nlabel = p.label\n\
         if False:\n    p.read()\nq = acquire()\nq = other\nq.read()\n",
    );
    let read = vec!["app.probe.Page.read".to_owned()];
    let expected = [
        ("p.read".into(), Unresolved, vec![]),
        ("p.read".into(), Resolved, read.clone()),
        ("acquire().read".into(), Resolved, read),
        ("q.read".into(), Unresolved, vec![]),
    ];
    assert_eq!(calls, expected);
    let label = vec!["app.probe.Page.label".into()];
    assert_eq!(attrs, [("p.label".into(), Resolved, label)]);
}
