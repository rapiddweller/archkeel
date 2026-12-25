// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

use super::*;
use crate::survey::targets::tests::survey_of;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::request::{PythonPhase, PythonRequest, PythonSettings, Scope, SourceInput};
use archkeel_facts::{CallFact, Section};
use archkeel_source::test_tree::Tree;

thread_local! {
    static CAPTURE: Cell<bool> = const { Cell::new(false) };
    static CAPTURED: RefCell<Vec<SourceCallCandidate>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn maybe_record(candidates: &[SourceCallCandidate]) {
    if CAPTURE.with(Cell::get) {
        CAPTURED.with(|cell| *cell.borrow_mut() = candidates.to_vec());
    }
}

fn ty_links(found: &crate::survey::Survey) -> Vec<(&str, &str, NavigationTrust)> {
    found
        .source_call_candidates
        .iter()
        .filter(|c| {
            matches!(
                &c.binding,
                NavigationBinding::Analyzer { producer } if producer == PRODUCER
            )
        })
        .map(|c| (c.expression.as_str(), c.target.as_str(), c.trust))
        .collect()
}

#[test]
fn ty_navigation_resolves_attribute_and_receiver_calls() {
    let tree = Tree::new(&[
        ("src/pkg/__init__.py", ""),
        (
            "src/pkg/svc.py",
            "class Helper:\n    def assist(self): pass\n\nclass Service:\n    def __init__(self):\n        self.helper = Helper()\n    def run(self):\n        self.helper.assist()\n",
        ),
        (
            "src/pkg/app.py",
            "from pkg.svc import Service\n\ndef entry(svc: Service):\n    svc.run()\n",
        ),
    ]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let links = ty_links(&found);
    assert!(
        links.contains(&(
            "self.helper.assist",
            "pkg.svc.Helper.assist",
            NavigationTrust::Linked
        )),
        "expected self.helper.assist -> pkg.svc.Helper.assist, got {links:?}"
    );
    assert!(
        links.contains(&("svc.run", "pkg.svc.Service.run", NavigationTrust::Linked)),
        "expected svc.run -> pkg.svc.Service.run, got {links:?}"
    );
}

#[test]
fn chained_calls_preserve_distinct_call_spans_without_colliding() {
    // Counter-example for Bug A: `Holder(x).make(y)`, `make_callable(x)()`, and `(make_callable(x))()`
    // share a start position with their inner call and must keep distinct CallFacts.
    let tree = Tree::new(&[
        ("src/pkg/__init__.py", ""),
        (
            "src/pkg/chain.py",
            "class Box:\n    def work(self): pass\n\nclass Holder:\n    def __init__(self, x): pass\n    def make(self, y) -> Box:\n        return Box()\n\nclass CallableTarget:\n    def __call__(self): pass\n\ndef make_callable(x) -> CallableTarget:\n    return CallableTarget()\n\ndef entry(holder: Holder, x, y):\n    Holder(x).make(y)\n    holder.make(x).work()\n    make_callable(x)()\n    (make_callable(x))()\n",
        ),
    ]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let links = ty_links(&found);
    assert!(
        links.contains(&("<call>", "pkg.chain.Holder.make", NavigationTrust::Linked)),
        "expected <call> (Holder(x).make(y)) -> pkg.chain.Holder.make, got {links:?}"
    );
    assert!(
        links.contains(&(
            "holder.make",
            "pkg.chain.Holder.make",
            NavigationTrust::Linked
        )),
        "expected holder.make -> pkg.chain.Holder.make, got {links:?}"
    );
    assert!(
        !links.iter().any(|(expr, target, _)| (*expr == "Holder"
            && *target == "pkg.chain.Holder.make")
            || *expr == "make_callable"),
        "chained outer call must not hijack inner call: {links:?}"
    );
    let outer_cand = found
        .source_call_candidates
        .iter()
        .find(|c| c.expression == "<call>" && c.target == "pkg.chain.Holder.make")
        .expect("Holder(x).make(y) candidate");
    let ctor_call = found
        .calls
        .iter()
        .find(|r| match r.payload() {
            CallFact::Calls(d) => d.expression == "Holder",
            _ => false,
        })
        .expect("Holder(x) call");
    assert_ne!(outer_cand.call_id, *ctor_call.fact_id());
}

#[test]
fn callable_parameters_on_def_line_never_resolve_to_enclosing_function() {
    // Counter-example for Bug B: `cls`, `operation`, and `send` sit on the `def` line and must
    // never match the enclosing function's SymbolFact.
    let tree = Tree::new(&[(
        "src/pkg/params.py",
        "class Factory:\n    @classmethod\n    def build(cls, operation, send):\n        operation()\n        send()\n        return cls\n\ndef outer(operation, send):\n    operation()\n    send()\n",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let links = ty_links(&found);
    assert!(
        !links.iter().any(|(_, target, _)| {
            *target == "pkg.params.Factory.build" || *target == "pkg.params.outer"
        }),
        "callable parameter on def line falsely mapped to enclosing def: {links:?}"
    );
}

#[test]
fn modified_and_hooked_receivers_are_not_linked_to_base_methods() {
    let tree = Tree::new(&[(
        "src/pkg/hooks.py",
        "class Base:\n    def run(self): return 1\n\nclass Good(Base):\n    pass\n\nclass Replaced(Base):\n    def __init__(self):\n        self.run = lambda: 2\n\nclass Hook(Base):\n    def __getattribute__(self, key):\n        return lambda: 3\n\ndef use_all():\n    a = Good()\n    b = Replaced()\n    c = Hook()\n    return (a.run(), b.run(), c.run())\n",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let run_links: Vec<_> = found
        .source_call_candidates
        .iter()
        .filter(|c| c.target == "pkg.hooks.Base.run")
        .map(|c| c.expression.as_str())
        .collect();
    assert_eq!(run_links, vec!["a.run"]);
}

#[test]
fn call_and_subscript_receivers_fail_closed_when_modified_hooked_or_unproven() {
    let tree = Tree::new(&[(
        "src/pkg/hooks.py",
        "class Base:\n    def run(self): return 1\n\nclass Good(Base):\n    pass\n\nclass Replaced(Base):\n    def __init__(self):\n        self.run = lambda: 2\n\nclass Hook(Base):\n    def __getattribute__(self, key):\n        return lambda: 3\n\nclass Response:\n    def __setstate__(self, state):\n        for k, v in state.items():\n            setattr(self, k, v)\n    def read(self): return b''\n\nclass Client:\n    def get(self) -> Response:\n        return Response()\n\ndef make_replaced() -> Replaced:\n    return Replaced()\n\ndef make_hook() -> Hook:\n    return Hook()\n\ndef check(client: Client, items: list[Hook], cond: bool):\n    make_replaced().run()\n    make_hook().run()\n    client.get().read()\n    items[0].run()\n    (items[0]).run()\n    (Good() if cond else Hook()).run()\n",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let analyzer: Vec<_> = found
        .source_call_candidates
        .iter()
        .filter(|c| matches!(c.binding, NavigationBinding::Analyzer { .. }))
        .filter(|c| c.target == "pkg.hooks.Base.run" || c.target == "pkg.hooks.Response.read")
        .collect();
    assert!(
        analyzer.is_empty(),
        "expected no unsafe links, got {analyzer:?}"
    );
}

#[test]
fn clean_constructor_subscript_and_super_receivers_link_without_false_positives() {
    let tree = Tree::new(&[(
        "src/pkg/clean.py",
        "class Base:\n    def run(self): return 1\n\nclass Good(Base):\n    pass\n\nclass CleanChild(Base):\n    def call_super(self):\n        return super().run()\n\nclass HookChild(Base):\n    def __getattribute__(self, k):\n        return lambda: 3\n    def call_super(self):\n        return super().run()\n\ndef check(clean_items: list[Good]):\n    Good().run()\n    clean_items[0].run()\n",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let links: Vec<_> = found
        .source_call_candidates
        .iter()
        .filter(|c| c.target == "pkg.clean.Base.run")
        .map(|c| (c.expression.as_str(), c.call_id.as_str()))
        .collect();
    // CleanChild.call_super, Good().run(), clean_items[0].run() = 3 links; HookChild.call_super skipped.
    assert_eq!(links.len(), 3, "expected 3 clean links, got {links:?}");
}

#[test]
fn self_and_cls_receivers_require_unshadowed_unmodified_owner() {
    let tree = Tree::new(&[(
        "src/pkg/self_cls.py",
        "class Base:\n    def run(self): return 1\n    @classmethod\n    def build(cls): return cls._make()\n    @classmethod\n    def _make(cls): return 2\n\nclass CleanChild(Base):\n    def caller(self):\n        return self.run()\n    @classmethod\n    def make_via_cls(cls):\n        return cls._make()\n\nclass ShadowedChild(Base):\n    def caller(self):\n        self = HookChild()\n        return self.run()\n\nclass StaticTrap(Base):\n    @staticmethod\n    def caller(self):\n        return self.run()\n\nclass ReplacedChild(Base):\n    def __init__(self):\n        self.run = lambda: 3\n    def caller(self):\n        return self.run()\n\nclass HookChild(Base):\n    def __getattribute__(self, name):\n        return lambda: 4\n    def caller(self):\n        return self.run()\n    @classmethod\n    def make_via_cls(cls):\n        return cls._make()\n",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let run_exprs: Vec<_> = found
        .source_call_candidates
        .iter()
        .filter(|c| c.target == "pkg.self_cls.Base.run")
        .map(|c| c.expression.as_str())
        .collect();
    assert_eq!(
        run_exprs,
        vec!["self.run"],
        "only CleanChild self.run() may link: {run_exprs:?}"
    );
    let cls_links: Vec<_> = found
        .source_call_candidates
        .iter()
        .filter(|c| c.target == "pkg.self_cls.Base._make")
        .collect();
    assert_eq!(
        cls_links.len(),
        2,
        "expected Base.build + CleanChild.make_via_cls, got {cls_links:?}"
    );
}

#[test]
fn a_class_call_keeps_its_written_declaration_without_a_direct_function_witness() {
    let tree = Tree::new(&[(
        "src/pkg/api.py",
        "class Output: pass\ndef run(): return Output()\n",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    assert!(found.direct_calls.is_empty());
    let candidate = found
        .source_call_candidates
        .iter()
        .find(|candidate| candidate.expression == "Output")
        .expect("written class call");
    assert_eq!(candidate.target, "pkg.api.Output");
    assert_ne!(candidate.call_evidence, candidate.declaration_evidence);
}

#[test]
fn a_nested_class_links_through_a_receiver_that_cannot_hide_it() {
    let tree = Tree::new(&[(
        "src/pkg/api.py",
        "class Box:
    class Plain: pass
    class Built:
        def __init__(self, x): self.x = x
    class Hidden: pass
    class HiddenBuilt:
        def __init__(self, x): self.x = x
    class Twice:
        def __init__(self, x): self.x = x
    class Twice: pass
    def __init__(self, other):
        self.Hidden = other
        self.HiddenBuilt = other
    def make(self): self.Plain(); self.Built(1)
    def hidden(self): self.Hidden(); self.HiddenBuilt(1); self.Twice()
class Child(Box):
    def inherit(self): self.Built(2)
class Override(Box):
    class Built:
        def __init__(self, x): self.x = x
    def own(self): self.Built(3)
class Hook:
    class Inner:
        def __init__(self, x): self.x = x
    def __getattribute__(self, name): return print
    def make(self): self.Inner(1)
def outside(): Box.Built(4)
",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let mut links: Vec<_> = ty_links(&found)
        .into_iter()
        .map(|(expression, target, _)| (expression, target))
        .collect();
    links.sort_unstable();
    assert_eq!(
        links,
        [
            ("Box.Built", "pkg.api.Box.Built"),
            ("self.Built", "pkg.api.Box.Built"),
            ("self.Built", "pkg.api.Box.Built"),
            ("self.Built", "pkg.api.Override.Built"),
            ("self.Plain", "pkg.api.Box.Plain"),
        ]
    );
}

#[test]
fn a_shadowed_class_name_has_no_module_declaration_candidate() {
    let tree = Tree::new(&[(
        "src/pkg/api.py",
        "class Output: pass\n\
         def parameter(Output): return Output()\n\
         def assigned():\n    Output = other\n    return Output()\n\
         def visible(): return Output()\n",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let valid: Vec<_> = found
        .source_call_candidates
        .iter()
        .filter(|candidate| candidate.target == "pkg.api.Output")
        .collect();
    assert_eq!(valid.len(), 1);
    assert_eq!(valid[0].expression, "Output");
    // Unlike S-03 `shadowed_sites`, `ty` proves local parameter/assignment bindings are not
    // `pkg.api.Output`, so local shadowing of a module name does not force `Partial`.
    assert_eq!(
        found.source_call_coverage,
        archkeel_facts::envelope::CollectionState::Complete
    );
}

#[test]
fn a_toplevel_call_without_a_call_record_does_not_claim_complete_navigation() {
    let tree = Tree::new(&[("src/pkg/api.py", "class Output: pass\nOutput()\n")]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    assert!(found.source_call_candidates.is_empty());
    assert_eq!(
        found.source_call_coverage,
        archkeel_facts::envelope::CollectionState::Partial
    );
}

#[test]
fn written_bindings_cite_both_locations_without_deciding_the_verdict() {
    let tree = Tree::new(&[
        ("src/pkg/__init__.py", ""),
        ("src/pkg/api.py", "class Output: pass\ndef parse(): pass\n"),
        (
            "src/pkg/client.py",
            "from .api import Output as Result\nfrom .api import parse\n\
             def helper(): pass\n\
             def run():\n    helper(); Result()\n    parse(); parse()\neval(payload)\n",
        ),
        (
            "src/pkg/clean.py",
            "def target(): pass\ndef caller(): return target()\n",
        ),
        (
            "src/pkg/shadow.py",
            "from .api import parse\ndef f(parse):\n    parse()\n",
        ),
        (
            "src/pkg/other.py",
            "from .api import Output as Result\nResult = fake\nResult()\n",
        ),
        (
            "src/pkg/dynamic.py",
            "import json\njson.loads('0')\nclient.parse()\n",
        ),
    ]);
    let plain = survey_of(&tree, &["src"], "pkg", false);
    let detailed = survey_of(&tree, &["src"], "pkg", true);
    assert_eq!(plain.coverage, detailed.coverage);
    assert_eq!(plain.calls, detailed.calls);
    assert!(plain.source_call_candidates.is_empty());
    let names: Vec<_> = detailed
        .calls
        .iter()
        .filter_map(|record| {
            let archkeel_facts::CallFact::Calls(data) = record.payload() else {
                return None;
            };
            (data.status == archkeel_facts::vocab::Status::Resolved)
                .then_some(data.targets.as_slice())
        })
        .flatten()
        .map(String::as_str)
        .collect();
    assert!(names.contains(&"pkg.client.helper"));
    assert!(names.contains(&"pkg.api.Output"));
    assert_eq!(
        names
            .iter()
            .filter(|name| **name == "pkg.api.parse")
            .count(),
        2
    );
    assert!(!detailed.unknowns.is_empty());
}

#[test]
fn qualified_calls_use_the_scoped_module_import_route() {
    let tree = Tree::new(&[
        ("src/pkg/__init__.py", ""),
        ("src/pkg/api.py", "class Output: pass\ndef parse(): pass\n"),
        (
            "src/pkg/client.py",
            "from . import api as endpoint\nimport pkg.api\ndef use():\n    endpoint.parse()\n    pkg.api.Output()\n    endpoint.missing()\ndef shadow(endpoint):\n    endpoint.parse()\ndef assigned():\n    endpoint = object()\n    endpoint.Output()\ndef callback():\n    return endpoint.parse\nimport json\njson.loads('0')\n",
        ),
    ]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let mut rows: Vec<_> = found
        .source_call_candidates
        .iter()
        .map(|c| (c.expression.as_str(), c.target.as_str()))
        .collect();
    rows.sort();
    assert_eq!(
        rows,
        [
            ("endpoint.parse", "pkg.api.parse"),
            ("pkg.api.Output", "pkg.api.Output")
        ]
    );
}

#[test]
#[ignore = "manual audit helper; run with LANE_T_REPO and LANE_T_OUT"]
fn lane_t_audit_repo() {
    let repo = std::env::var("LANE_T_REPO").expect("LANE_T_REPO");
    let out = std::env::var("LANE_T_OUT").expect("LANE_T_OUT");
    let roots: Vec<String> = std::env::var("LANE_T_ROOTS")
        .expect("LANE_T_ROOTS")
        .split(',')
        .map(str::to_owned)
        .collect();
    let namespace = std::env::var("LANE_T_NAMESPACE").unwrap_or_default();
    let exclude_tests = std::env::var("LANE_T_EXCLUDE_TESTS").as_deref() == Ok("1");
    let code_index = std::env::var("LANE_T_CODE_INDEX").as_deref() == Ok("1");

    let request = PythonRequest {
        protocol_version: archkeel_facts::protocol::Version::V19,
        source: SourceInput {
            root: repo,
            git_head: "a".repeat(40),
            dirty: archkeel_facts::envelope::Dirty::Known(false),
        },
        scope: Scope {
            roots,
            namespace,
            exclude_test_sources: Some(exclude_tests),
        },
        resolver: PythonSettings {
            code_index,
            phase: PythonPhase::Imports,
            import_roots_ambiguous: false,
            python: None,
            interpreter: None,
        },
    };

    CAPTURE.with(|c| c.set(true));
    let (reply, state) = crate::typed_reply_with_navigation(
        &request,
        true,
        &[],
        Some("pyproject.toml"),
        archkeel_source::ReadScope::Whole,
    )
    .unwrap();
    CAPTURE.with(|c| c.set(false));
    let ty_raw = CAPTURED.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
    crate::claims::check(&reply.facts).expect("claims check passes");
    let payload = build_audit_json(&reply, state, &ty_raw);
    std::fs::write(out, serde_json::to_string_pretty(&payload).unwrap()).unwrap();
}

fn build_audit_json(
    reply: &archkeel_facts::envelope::Reply,
    state: archkeel_facts::envelope::CollectionState,
    ty_raw: &[SourceCallCandidate],
) -> serde_json::Value {
    let ev_map: HashMap<_, _> = reply
        .facts
        .evidence
        .iter()
        .map(|e| (e.id.as_str(), e))
        .collect();
    let mut calls = Vec::new();
    for r in reply
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .flatten()
    {
        let CallFact::Calls(data) = r.payload() else {
            continue;
        };
        let ev = r
            .evidence_ids
            .first()
            .and_then(|id| ev_map.get(id.as_str()));
        calls.push(serde_json::json!({
            "call_id": r.fact_id().as_str(),
            "expression": data.expression,
            "status": format!("{:?}", data.status),
            "targets": data.targets,
            "source_definition_id": format!("{:?}", data.source_definition_id),
            "file": ev.map(|e| e.file.as_str()),
            "line": ev.map(|e| e.line),
            "col": ev.map(|e| e.column),
        }));
    }

    let fmt_cand = |c: &SourceCallCandidate| {
        let cev = ev_map.get(c.call_evidence.as_str());
        let tev = ev_map.get(c.declaration_evidence.as_str());
        let kind = match &c.binding {
            NavigationBinding::Module => "module",
            NavigationBinding::Import { .. } => "import",
            NavigationBinding::StarExport { .. } => "star_export",
            NavigationBinding::Constructed { .. } => "constructed",
            NavigationBinding::Receiver { .. } => "receiver",
            NavigationBinding::Analyzer { .. } => "analyzer",
        };
        serde_json::json!({
            "call_id": c.call_id.as_str(),
            "call_file": cev.map(|e| e.file.as_str()),
            "call_line": cev.map(|e| e.line),
            "call_col": cev.map(|e| e.column),
            "expression": c.expression,
            "target_file": tev.map(|e| e.file.as_str()),
            "target_line": tev.map(|e| e.line),
            "target_qualified": c.target,
            "binding_kind": kind,
        })
    };

    let mut old_only = Vec::new();
    let mut merged = Vec::new();
    for c in &reply.facts.source_call_candidates {
        let row = fmt_cand(c);
        if !matches!(c.binding, NavigationBinding::Analyzer { .. }) {
            old_only.push(row.clone());
        }
        merged.push(row);
    }
    let ty_all: Vec<_> = ty_raw.iter().map(fmt_cand).collect();
    let mut direct = BTreeMap::new();
    for (cid, did, _) in reply.facts.direct_calls.iter().flatten() {
        direct.insert(cid.as_str(), did.as_str());
    }

    serde_json::json!({
        "source_call_coverage": format!("{state:?}"),
        "calls_count": calls.len(),
        "direct_calls_count": direct.len(),
        "old_candidates_count": old_only.len(),
        "ty_raw_candidates_count": ty_all.len(),
        "merged_candidates_count": merged.len(),
        "calls": calls,
        "old_candidates": old_only,
        "ty_raw_candidates": ty_all,
        "merged_candidates": merged,
    })
}
