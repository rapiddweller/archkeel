// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Status, Use};
use archkeel_facts::{CallFact, FactData, ReferenceFact, SymbolFact};
use archkeel_source::test_tree::Tree;

use super::{request, Prepared};
use crate::survey::{survey, Survey};

fn collect(text: &str, code: bool) -> Survey {
    collect_files(&[("src/app/module.py", text)], code)
}

fn collect_files(files: &[(&str, &str)], code: bool) -> Survey {
    let tree = Tree::new(files);
    let mut input = request(&tree.path());
    input.resolver.code_index = code;
    let mut prepared = Prepared::of(&input).unwrap();
    prepared.navigation = true;
    survey(&prepared).unwrap()
}

#[test]
fn a_decorated_body_does_not_prove_an_imported_call() {
    let files = [
        ("src/app/__init__.py", ""),
        (
            "src/app/a.py",
            "def replace(f): return None
@replace
def run(): pass
def keep(): pass
",
        ),
        (
            "src/app/b.py",
            "from app.a import run, keep
run()
keep()
",
        ),
        (
            "src/app/c.py",
            "def wrap():
    def inner():
        if False: len([])
    return inner
",
        ),
    ];
    let base = collect_files(&files, false);
    let code = collect_files(&files, true);
    let row = base
        .coverage
        .measures
        .iter()
        .flatten()
        .find(|row| row.module.as_str() == "app.b")
        .unwrap();
    assert_eq!(
        (row.calls_total, row.calls_resolved, row.calls_unresolved),
        (2, 1, 1)
    );
    assert_eq!(code.coverage.measures, base.coverage.measures);
    assert_eq!(code.direct_calls, base.direct_calls);
}

/// Base keeps each written call and its name, without a target.
fn written_only(found: &Survey) -> bool {
    found.calls.iter().all(|row| {
        matches!(row.payload(), CallFact::Calls(call)
            if call.targets.is_empty() && call.open_name.is_some())
    })
}

fn callers<'a>(found: &'a Survey, target: &str) -> Vec<&'a str> {
    let mut callers = Vec::new();
    for candidate in &found.source_call_candidates {
        if candidate.target != target {
            continue;
        }
        let call = found
            .calls
            .iter()
            .find_map(|row| match row.payload() {
                CallFact::Calls(data) if row.fact_id() == &candidate.call_id => Some(data),
                _ => None,
            })
            .unwrap();
        assert_eq!(call.status, Status::Unresolved);
        assert!(call.targets.is_empty());
        let source = found
            .symbols
            .iter()
            .find(|row| matches!(&call.source_definition_id, Nullable::Value(id) if row.fact_id() == id))
            .unwrap();
        let fields = source.payload().fields();
        assert_eq!(fields.qualified_name, Some(call.source_scope.as_str()));
        callers.push(call.source_scope.as_str());
    }
    callers.sort();
    callers
}

#[test]
fn code_keeps_external_sites_without_a_verification_target() -> Result<(), &'static str> {
    let text = "from vendor import send
import transport
def run(items):
    send(items)
    transport.emit(items)
    return len(items)
";
    let base = collect(text, false);
    let code = collect(text, true);
    assert!(written_only(&base));
    assert_eq!(base.coverage.measures, code.coverage.measures);
    assert_eq!(base.direct_calls, code.direct_calls);
    assert!(code.source_call_candidates.is_empty());
    let mut expressions = Vec::new();
    for row in &code.calls {
        let CallFact::Calls(data) = row.payload() else {
            return Err("expected a written call");
        };
        assert_eq!(data.source_scope, "app.module.run");
        assert_eq!(data.status, Status::Unresolved);
        assert!(data.targets.is_empty());
        assert_eq!(row.evidence_ids.len(), 1);
        expressions.push(data.expression.as_str());
    }
    assert_eq!(expressions, ["send", "transport.emit", "len"]);
    Ok(())
}

#[test]
fn nested_body_has_a_lexical_parent_and_no_verification_witness() {
    let text = "def work(): pass
def outer():
    def inner():
        return work()
    return inner
";
    let base = collect(text, false);
    let code = collect(text, true);
    assert!(written_only(&base));
    assert_eq!(base.symbols.len(), 2);
    assert_eq!(code.calls.len(), 1);
    assert_eq!(
        callers(&code, "app.module.work"),
        ["app.module.outer.inner"]
    );
    assert_eq!(code.direct_calls, base.direct_calls);
    assert_eq!(code.references.len(), base.references.len());
    let outer = code.symbols.iter().find(|r| r.title == "outer").unwrap();
    let data = code
        .symbols
        .iter()
        .find_map(|r| match r.payload() {
            SymbolFact::Function(data) if r.title == "inner" => Some(data),
            _ => None,
        })
        .unwrap();
    assert_eq!(data.lexical_parent_id.as_ref(), Some(outer.fact_id()));
    assert_eq!(data.parent, None);
    assert_eq!(data.source_binding_unique, None);
}

#[test]
fn property_and_decorated_bodies_only_supply_callers() {
    let text = "def step(): pass
def replace(func): return None
@replace
def invoke():
    def inner(): step()
    return inner
class Item:
    @property
    def value(self):
        return lambda: step()
def consume(x: Item):
    invoke()
    x.value()
";
    let base = collect(text, false);
    let code = collect(text, true);
    assert!(callers(&base, "app.module.step").is_empty());
    assert_eq!(
        callers(&code, "app.module.step"),
        [
            "app.module.Item.value.<lambda@10:15>",
            "app.module.invoke.inner",
        ]
    );
    assert_eq!(code.direct_calls, base.direct_calls);
}

#[test]
fn each_accessor_of_a_property_supplies_its_callers() {
    let text = "def load(): pass
def store(): pass
def drop(): pass
class Item:
    @property
    def value(self): return load()
    @value.setter
    def value(self, new): store()
    @value.deleter
    def value(self): drop()
class Child(Item):
    @property
    def value(self): return load()
    @value.setter
    def value(self, new): store()
def consume(x: Item):
    x.value; x.value = 1; x.value(); del x.value
";
    let base = collect(text, false);
    let code = collect(text, true);
    let both = ["app.module.Child.value", "app.module.Item.value"];
    assert_eq!(callers(&code, "app.module.load"), both);
    assert_eq!(callers(&code, "app.module.store"), both);
    assert_eq!(callers(&code, "app.module.drop"), both[1..]);
    assert!(callers(&base, "app.module.load").is_empty());
    assert_eq!(code.direct_calls, base.direct_calls);
    let accessors: std::collections::HashSet<_> = code
        .symbols
        .iter()
        .filter(|row| row.payload().fields().qualified_name == Some("app.module.Item.value"))
        .map(|row| row.fact_id())
        .collect();
    assert_eq!(accessors.len(), 3);
}

#[test]
fn a_replaced_body_keeps_its_written_caller_in_code() {
    let text =
        "def step(): pass\nclass Item:\n    def value(self): step()\n    def value(self): pass\n";
    assert_eq!(
        callers(&collect(text, true), "app.module.step"),
        ["app.module.Item.value"]
    );
    assert!(callers(&collect(text, false), "app.module.step").is_empty());
}

#[test]
fn a_context_manager_of_the_standard_library_links_to_its_written_body() {
    for (import, decorator, def) in [
        (
            "from contextlib import contextmanager",
            "contextmanager",
            "def",
        ),
        ("from contextlib import contextmanager as cm", "cm", "def"),
        ("import contextlib", "contextlib.contextmanager", "def"),
        ("import contextlib as lib", "lib.contextmanager", "def"),
        (
            "from contextlib import asynccontextmanager",
            "asynccontextmanager",
            "async def",
        ),
    ] {
        let text = format!(
            "{import}
@{decorator}
{def} lease(): yield
class Box:
    @{decorator}
    {def} open(self): yield
    def use(self): self.open()
class Hidden(Box):
    def __init__(self, other): self.open = other
    def use(self): self.open()
def run(): return lease()
"
        );
        let base = collect(&text, false);
        let code = collect(&text, true);
        assert_eq!(
            callers(&code, "app.module.lease"),
            ["app.module.run"],
            "{text}"
        );
        assert_eq!(
            callers(&code, "app.module.Box.open"),
            ["app.module.Box.use"],
            "{text}"
        );
        assert!(callers(&base, "app.module.lease").is_empty());
        assert_eq!(code.direct_calls, base.direct_calls);
    }
}

#[test]
fn decorator_rebinding_does_not_add_verified_calls() {
    let import = "from contextlib import contextmanager\n";
    let body = "def lease(): yield\n";
    let swap = "def swap():\n    global contextmanager\n    ";
    for text in [
        format!("def contextmanager(f): return None\n@contextmanager\n{body}"),
        format!("{import}def wrap(f): return None\n@wrap\n@contextmanager\n{body}"),
        format!("{import}def wrap(f): return None\n@contextmanager\n@wrap\n{body}"),
        format!("{import}@contextmanager\n{body}lease = other\n"),
        format!("{import}@contextmanager\n{body}def swap():\n    global lease\n    lease = other\n"),
        format!("{import}contextmanager = other\n@contextmanager\n{body}"),
        format!("try:\n    {import}except ImportError:\n    def contextmanager(f): return None\n@contextmanager\n{body}"),
        format!("from contextlib import closing\n@closing\n{body}"),
        format!("{import}{swap}contextmanager = own\nswap()\n@contextmanager\n{body}"),
        format!("{import}{swap}from app.own import contextmanager\nswap()\n@contextmanager\n{body}"),
        format!("import contextlib\ndef swap():\n    global contextlib\n    import own as contextlib\n@contextlib.contextmanager\n{body}"),
        format!("from other import contextmanager\n@contextmanager\n{body}"),
        format!("import functools\n@functools.cache\n{body}"),
    ] {
        let text = format!("{text}def run(): return lease()\n");
        assert_eq!(collect(&text, true).direct_calls, collect(&text, false).direct_calls, "{text}");
    }
    let own = "def contextmanager(f): return None\n";
    let user = format!("from app.contextlib import contextmanager\n@contextmanager\n{body}def run(): return lease()\n");
    let files = [
        ("src/app/contextlib.py", own),
        ("src/app/module.py", user.as_str()),
    ];
    assert_eq!(
        collect_files(&files, true).direct_calls,
        collect_files(&files, false).direct_calls
    );
}

#[test]
fn a_nested_class_keeps_the_written_constructor_call() {
    let text = "class Box:
    class Plain: pass
    class Built:
        def __init__(self, x): self.x = x
    class Twice: x = 1
    class Twice: pass
    def __new__(cls): return object.__new__(cls)
    def __init__(self, other): self.Plain = other
    def plain(self): type(self).Plain(); self.__class__.Plain(); Box.Plain()
    def twice(self): self.Twice()
class Sets:
    class Plain: pass
    class Built:
        def __init__(self, x): self.x = x
    def __setattr__(self, name, value): pass
    def plain(self): self.Plain()
class Good:
    class Built:
        def __init__(self, x): self.x = x
    def built(self): self.Built(1)
class Child(Good):
    def built(self): self.Built(2)
class Override(Good):
    class Built:
        def __init__(self, x): self.x = x
    def built(self): self.Built(3)
def outside(): Good.Built(4)
";
    let found = collect(text, true);
    assert!(found.calls.iter().any(|row| matches!(row.payload(),
        CallFact::Calls(call) if call.expression == "Good.Built" && call.source_scope == "app.module.outside"
    )));
    assert!(found
        .source_call_candidates
        .iter()
        .any(|link| { link.expression == "Good.Built" && link.target == "app.module.Good.Built" }));
}

#[test]
fn nested_method_body_uses_the_lexical_scope_and_the_captured_receiver() {
    let code = collect(
        "def work(): pass
class Service:
    def work(self): pass
    def outer(self):
        def inner():
            work()
            return self.work()
        return inner
",
        true,
    );
    assert_eq!(
        callers(&code, "app.module.work"),
        ["app.module.Service.outer.inner"]
    );
    assert_eq!(
        callers(&code, "app.module.Service.work"),
        ["app.module.Service.outer.inner"]
    );
    assert!(code.direct_calls.is_empty());
}

#[test]
fn repeated_nested_names_keep_their_own_source_records() {
    let code = collect(
        "def run(): pass
def outer(flag):
    if flag:
        def inner(): return run()
    else:
        def inner(): return run()
    return inner
",
        true,
    );
    let ids = code
        .calls
        .iter()
        .filter_map(|row| match row.payload() {
            CallFact::Calls(data) => Some(&data.source_definition_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert_eq!(
        callers(&code, "app.module.run"),
        ["app.module.outer.inner"; 2]
    );
}

#[test]
fn decorator_and_default_calls_belong_to_the_enclosing_body() {
    let code = collect(
        "def make(): pass
def outer():
    @make()
    def inner(x=make()):
        return lambda y=make(): make()
    return inner
class Item:
    @make()
    def method(self, x=make()): pass
",
        true,
    );
    assert_eq!(code.calls.len(), 6);
    let mut scopes: Vec<_> = code
        .calls
        .iter()
        .filter_map(|row| match row.payload() {
            CallFact::Calls(call) if call.expression == "make" => Some(call.source_scope.as_str()),
            _ => None,
        })
        .collect();
    scopes.sort_unstable();
    assert_eq!(
        scopes,
        [
            "app.module.Item",
            "app.module.Item",
            "app.module.outer",
            "app.module.outer",
            "app.module.outer.inner",
            "app.module.outer.inner.<lambda@5:15>",
        ]
    );
}

#[test]
fn two_lambdas_on_one_line_have_distinct_stable_callers() {
    let text = "def run(): pass
def outer():
    return lambda: run(), lambda: run()
";
    let code = collect(text, true);
    let again = collect(text, true);
    assert_eq!(
        callers(&code, "app.module.run"),
        [
            "app.module.outer.<lambda@3:11>",
            "app.module.outer.<lambda@3:26>",
        ]
    );
    let ids = |survey: &Survey| {
        survey
            .calls
            .iter()
            .map(|r| r.fact_id().clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&code), ids(&again));
    assert_ne!(code.calls[0].fact_id(), code.calls[1].fact_id());
}

#[test]
fn shadowed_or_dead_calls_do_not_reach_the_module_function() {
    let code = collect(
        "def run(): pass
def outer():
    def inner(run): return run()
    if False:
        def skipped(): return run()
    def late(): return run()
    run = 1
    return lambda run: run()
",
        true,
    );
    assert_eq!(code.calls.len(), 4);
    assert!(callers(&code, "app.module.run").is_empty());
    assert!(code.direct_calls.is_empty());
}

/// The open name and the targets of each call of `app.user` after Verification.
fn verified(files: &[(&str, &str)]) -> Vec<(String, Option<String>, Vec<String>)> {
    let tree = Tree::new(files);
    let mut prepared = Prepared::of(&request(&tree.path())).unwrap();
    prepared.verification = true;
    let found = survey(&prepared).unwrap();
    let mut rows = Vec::new();
    for row in found.calls {
        if let CallFact::Calls(call) = row.data {
            if call.source_module.as_str() == "app.user" {
                rows.push((call.expression, call.open_name, call.targets));
            }
        }
    }
    rows
}

#[test]
fn verification_keeps_a_name_open_unless_the_target_is_decided() {
    let hidden = "class Tool:
    def run(self): return 1
    @property
    def prop(self): return thing
def thing(): return 1
def factory():
    class Inner:
        def go(self): return 1
    return Inner()
TOOL = Tool()
";
    let user = "import app, json
from app.facade import thing, factory, TOOL
from app import facade
from typing import Any
def own(): return 1
def use(value: Any, call):
    def nested(): return 1
    thing()
    facade.thing()
    json.dumps({})
    own()
    nested()
    app.start()
    TOOL.run()
    TOOL.prop()
    factory().go()
    value.run()
    call()
    getattr(TOOL, 'run')()
class Child(facade.Tool):
    def run(self): return super().run()
";
    let rows = verified(&[
        ("src/app/__init__.py", "def start(): return 1\n"),
        ("src/app/hidden.py", hidden),
        (
            "src/app/facade.py",
            "from app.hidden import thing, factory, TOOL, Tool\n",
        ),
        ("src/app/user.py", user),
    ]);
    let seen = |expression: &str| {
        let row = rows.iter().find(|row| row.0 == expression).unwrap();
        (row.1.as_deref(), row.2.join(" "))
    };
    // Decided: a written import, code outside the project, or the same module.
    let decided = |target: &str| (None, target.to_owned());
    assert_eq!(seen("thing"), decided("app.hidden.thing"));
    assert_eq!(seen("facade.thing"), decided("app.hidden.thing"));
    assert_eq!(seen("json.dumps"), decided(""));
    assert_eq!(seen("own"), decided("app.user.own"));
    assert_eq!(seen("nested").0, None);
    assert_eq!(seen("app.start"), decided("app.start"));
    // Linked to another module without a written import of the target.
    let linked = |name, target: &str| (Some(name), target.to_owned());
    assert_eq!(seen("TOOL.run"), linked("run", "app.hidden.Tool.run"));
    assert_eq!(seen("TOOL.prop"), linked("prop", "app.hidden.Tool.prop"));
    assert_eq!(seen("super().run"), linked("run", "app.hidden.Tool.run"));
    let inner = linked("go", "app.hidden.factory.Inner.go");
    assert_eq!(seen("factory().go"), inner);
    // No target.
    assert_eq!(seen("value.run"), linked("run", ""));
    assert_eq!(seen("call"), linked("call", ""));
}

type SiteRows = Vec<(String, Status, Vec<String>)>;

/// The calls and the attribute reads of one module after Verification.
fn collect_module_sites(source: &str) -> (SiteRows, SiteRows) {
    collect_sites(&[("src/app/__init__.py", ""), ("src/app/user.py", source)])
}

fn collect_sites(files: &[(&str, &str)]) -> (SiteRows, SiteRows) {
    let tree = Tree::new(files);
    let mut prepared = Prepared::of(&request(&tree.path())).unwrap();
    prepared.verification = true;
    let found = survey(&prepared).unwrap();
    let mut calls = Vec::new();
    for row in found.calls {
        if let CallFact::Calls(call) = row.data {
            calls.push((call.expression, call.status, call.targets));
        }
    }
    let mut attributes = Vec::new();
    for row in found.references {
        if let ReferenceFact::References(read) = row.data {
            if read.use_ == Use::Attribute {
                attributes.push((read.expression, read.status, read.targets));
            }
        }
    }
    (calls, attributes)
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
        vec!["app.user.Order.from_dict".to_owned()]
    )));
    assert!(calls.contains(&(
        "built.total".to_owned(),
        Status::Resolved,
        vec!["app.user.Order.total".to_owned()]
    )));
    assert!(attrs.contains(&(
        "built.total().cents".to_owned(),
        Status::Resolved,
        vec!["app.user.Money.cents".to_owned()]
    )));
    assert!(attrs.contains(&(
        "order.order_id".to_owned(),
        Status::Resolved,
        vec!["app.user.Order.order_id".to_owned()]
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
        vec!["app.user.Order.total".to_owned()]
    )));
    assert!(calls.contains(&("x.total".to_owned(), Status::Unresolved, Vec::new())));
    for expr in ["self._secret", "order._secret", "Order._secret"] {
        assert!(attrs.contains(&(expr.to_owned(), Status::Unresolved, Vec::new())));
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
    let read = vec!["app.user.Page.read".to_owned()];
    // Pyrefly reads the sole type of `p`, also before the assignment. Dead code keeps no target.
    let expected = [
        ("p.read".into(), Resolved, read.clone()),
        ("p.read".into(), Resolved, read.clone()),
        ("acquire().read".into(), Resolved, read),
        ("p.read".into(), Unresolved, vec![]),
        ("q.read".into(), Unresolved, vec![]),
    ];
    let members = calls.into_iter().filter(|row| row.0 != "acquire");
    assert_eq!(members.collect::<SiteRows>(), expected);
    let label = vec!["app.user.Page.label".into()];
    assert_eq!(attrs, [("p.label".into(), Resolved, label)]);
}

#[test]
fn a_read_names_each_written_class_that_can_stand_behind_the_value() {
    let head = "class One:
    size: int = 1
class Two:
    size: int = 2
class Sub(One):
    size: int = 3
";
    let targets = |body: &str| {
        let (_, reads) = collect_module_sites(&format!("{head}{body}"));
        let (_, status, targets) = reads
            .into_iter()
            .find(|row| row.0.ends_with("size"))
            .unwrap();
        let names = targets
            .iter()
            .map(|name| name.trim_start_matches("app.user.").to_owned());
        (status, names.collect::<Vec<_>>().join(" "))
    };
    let one = (Status::Resolved, "One.size".to_owned());
    assert_eq!(targets("def f(s: One): return s.size\n"), one);
    assert_eq!(targets("def f(s: One | None): return s and s.size\n"), one);
    let both = (Status::PartiallyResolved, "One.size Two.size".to_owned());
    for body in [
        "def f(s: One | Two): return s.size\n",
        "def f(s: Two | One): return s.size\n",
        "def f(s: One, c):\n    if c: s = Two()\n    return s.size\n",
        "def f(a: One, b: Two): return (a or b).size\n",
        "def f(a: One, b: Two): return max(a, b).size\n",
        "def f(o):\n    if isinstance(o, (One, Two)): return o.size\n",
        "def f(a: One, b: Two):\n    for s in [a, b]: return s.size\n",
        "def f(o):\n    match o:\n        case One() | Two(): return o.size\n",
        "def g(c, a: One, b: Two): return a if c else b\ndef f(c, a: One, b: Two): return g(c, a, b).size\n",
    ] {
        assert_eq!(targets(body), both, "{body}");
    }
    let family = (Status::PartiallyResolved, "One.size Sub.size".to_owned());
    assert_eq!(targets("def f(s: One | Sub): return s.size\n"), family);
    // An argument is no possible type of a call whose return type the project writes.
    let made = "def make(b: Two) -> One: ...\ndef f(b: Two, c):\n    s = make(b)\n    if c: s = make(b)\n    return s.size\n";
    assert_eq!(
        targets(made),
        (Status::PartiallyResolved, "One.size".to_owned())
    );
    let made = "def make(b: Two) -> One: ...\ndef f(a: One, b: Two): return (a or make(b)).size\n";
    assert_eq!(targets(made).1, "One.size");
    // A type that is not resolved names no member, so the read stays open.
    let missing = "from absent import Missing\ndef f(s: One | Missing): return s.size\n";
    assert_eq!(targets(missing), (Status::PartiallyResolved, String::new()));
    let open = (Status::PartiallyResolved, String::new());
    let unknown = (Status::Unresolved, String::new());
    let alias = "from typing import TypeAlias\n";
    for (row, expected) in [
        ("Row: TypeAlias = One", &one),
        ("Row: TypeAlias = One | Two", &both),
        ("Row: TypeAlias = One\nRow = Two", &open),
        ("if other:\n    Row: TypeAlias = One", &open),
        ("Row: TypeAlias = One | list[\"Row\"]", &open),
        // Pyrefly names no member, so the receiver type is unknown.
        ("Row: TypeAlias = Missing", &unknown),
        ("Base: TypeAlias = One | Two\nRow: TypeAlias = Base", &open),
        // A plain assignment has no alias fact.
        ("Row = One", &open),
    ] {
        let body = format!("{alias}{row}\ndef f(s: Row | None): return s and s.size\n");
        assert_eq!(&targets(&body), expected, "{row}");
    }
    let nested = "Base: TypeAlias = One | Two\nRow: TypeAlias = list[Base]\n";
    let nested = format!("{alias}{nested}def f(s: Row | None): return s and s[0].size\n");
    assert_eq!(targets(&nested), open);
    let types = format!("{head}{alias}Row: TypeAlias = One | Two\n");
    let user = "from app.types import Row\ndef f(s: Row | None): return s and s.size\n";
    let found = collect_sites(&[("src/app/types.py", &types), ("src/app/user.py", user)]);
    let read = found.1.into_iter().find(|row| row.0 == "s.size").unwrap();
    assert_eq!(read.2, ["app.types.One.size", "app.types.Two.size"]);
    let whole = format!("{alias}Row: TypeAlias = One | Two\ndef f(s: Row): return s.size\n");
    assert_eq!(targets(&whole), both);
}

#[test]
fn a_call_that_pyrefly_skips_takes_the_name_of_its_plain_import() {
    let status = |files: &[(&str, &str)]| {
        let rows = verified(files);
        let row = rows.into_iter().find(|row| row.0.ends_with("run"));
        row.unwrap().1
    };
    let call = "def go():\n    if sys.platform == \"win32\": subprocess.run([])\n";
    let user = |head: &str| format!("import sys\n{head}\n{call}");
    let one = |head: &str| status(&[("src/app/user.py", &user(head))]);
    assert_eq!(one("import subprocess"), None);
    let open = Some("run".to_owned());
    for head in [
        "import subprocess\nsubprocess = other",
        "try: import subprocess\nexcept ImportError: subprocess = None",
        "from absent import *\nimport subprocess",
    ] {
        assert_eq!(one(head), open, "{head}");
    }
    let parameter = user("import subprocess").replace("go()", "go(subprocess)");
    assert_eq!(status(&[("src/app/user.py", &parameter)]), open);
    let own = user("from app import subprocess");
    let files = [
        ("src/app/user.py", own.as_str()),
        ("src/app/subprocess.py", "def run(x): ...\n"),
    ];
    assert_eq!(status(&files), open);
}
