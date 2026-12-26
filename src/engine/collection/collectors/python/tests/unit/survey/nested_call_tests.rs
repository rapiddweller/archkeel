// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, FactData, SymbolFact};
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
    assert!(base.calls.is_empty());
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
    assert!(base.calls.is_empty());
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
fn a_replaced_body_supplies_no_caller() {
    for class in [
        "    def value(self): step()\n    def value(self): pass\n",
        "    @property\n    def value(self): step()\n    def value(self): pass\n",
        "    @property\n    def value(self): step()\n    @property\n    def value(self): pass\n",
        "    @property\n    def value(self): step()\n    @value.getter\n    def value(self): pass\n",
        "    @property\n    def value(self): pass\n    @value.setter\n    def value(self, new): step()\n    @value.setter\n    def value(self, new): pass\n",
        "    @property\n    def value(self): step()\n    @other.setter\n    def value(self, new): pass\n",
        "    @property\n    def value(self): step()\n    @value.setter\n    @wrap\n    def value(self, new): pass\n",
        "    @property\n    def value(self): step()\n    @setter\n    def value(self, new): step()\n",
        "    @property\n    def value(self): step()\n    @deleter\n    def value(self): step()\n",
        "    @value.property\n    def value(self): step()\n    @value.setter\n    def value(self, new): step()\n",
        "    @property\n    def value(self): step()\n    @value.setter\n    def value(self, new): pass\n    value = other\n",
        "    property = other\n    @property\n    def value(self): step()\n    @value.setter\n    def value(self, new): pass\n",
    ] {
        let text = format!("def step(): pass\nclass Item:\n{class}");
        assert!(
            callers(&collect(&text, true), "app.module.step").is_empty(),
            "{class}"
        );
    }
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
