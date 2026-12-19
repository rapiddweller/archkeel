// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::survey::targets::tests::survey_of;
use archkeel_source::test_tree::Tree;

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
    assert_eq!(
        found.source_call_coverage,
        archkeel_facts::envelope::CollectionState::Partial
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
        ("src/pkg/client.py", "from .api import Output as Result\nfrom .api import parse\ndef helper(): pass\ndef run():\n    helper(); Result()\n    parse(); parse()\neval(payload)\n"),
        ("src/pkg/clean.py", "def target(): pass\ndef caller(): return target()\n"),
        ("src/pkg/shadow.py", "from .api import parse\ndef f(parse):\n    parse()\n"),
        ("src/pkg/other.py", "from .api import Output as Result\nResult = fake\nResult()\n"),
        ("src/pkg/dynamic.py", "import json\njson.loads('0')\nclient.parse()\n"),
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
            r"
from . import api as endpoint
import pkg.api
def use():
    endpoint.parse()
    pkg.api.Output()
    endpoint.missing()
def shadow(endpoint):
    endpoint.parse()
def assigned():
    endpoint = object()
    endpoint.Output()
def callback():
    return endpoint.parse
import json
json.loads('0')
",
        ),
    ]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let rows: Vec<_> = found
        .source_call_candidates
        .iter()
        .map(|c| (c.expression.as_str(), c.target.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("endpoint.parse", "pkg.api.parse"),
            ("pkg.api.Output", "pkg.api.Output")
        ]
    );
}

#[test]
fn receiver_navigation_respects_scope_and_method_kind() {
    let tree = Tree::new(&[(
        "src/pkg/ui.py",
        r"
class View:
    def draw(self): pass
    def run(this):
        this.draw()
        def inner(this):
            this.draw()
        return lambda this: this.draw()
    def replaced(self):
        self = another()
        self.draw()
    @staticmethod
    def utility(self):
        self.draw()
    @classmethod
    def construct(cls):
        cls.draw()
    def unknown(self):
        self.external()
        self.utility()
",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let rows: Vec<_> = found
        .source_call_candidates
        .into_iter()
        .filter(|c| {
            !matches!(
                c.binding,
                archkeel_facts::nested::NavigationBinding::Analyzer { .. }
            )
        })
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (&*rows[0].expression, &*rows[0].target),
        ("this.draw", "pkg.ui.View.draw")
    );
}
