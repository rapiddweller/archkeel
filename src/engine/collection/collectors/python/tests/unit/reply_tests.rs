// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the host decodes this reply (`facts_codec.decode_response`) and refuses 10.0.0.
// Admission refuses it too. `tests/test_collector_native_python_reply.py` compares it with Python.

use std::io::Read;

use archkeel_facts::envelope::{ProtocolVersion, Reply, RequirementState};
use archkeel_facts::request::PythonRequest;
use archkeel_facts::CommonData;
use archkeel_source::test_tree::Tree;
use archkeel_wire::request::decode_python;
use flate2::read::ZlibDecoder;
use serde_json::{json, Value};

use super::*;

#[path = "survey/nested_call_tests.rs"]
mod nested_call_tests;

const BUILD: Build<'static> = Build {
    version: "0.0.0",
    code_digest: "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
};

fn request(root: &str) -> PythonRequest {
    let raw = json!({
        "protocol_version": "19.0.0",
        "source": {"root": root, "git_head": "a".repeat(40), "dirty": false},
        "scope": {"roots": ["src"], "namespace": "app", "exclude_test_sources": false},
        "resolver": {"language": "python", "phase": "imports", "interpreter": {
            "version": "3.12.10", "stdlib_module_names": ["os"], "builtin_module_names": ["sys"]}},
    });
    decode_python(raw.to_string().as_bytes()).unwrap()
}

fn decoded(files: &[(&str, &str)]) -> (Reply, Value) {
    let tree = Tree::new(files);
    let request = request(&tree.path());
    let prepared = Prepared::of(&request).unwrap();
    let survey = crate::survey::survey(&prepared).unwrap();
    let bytes = reply(&prepared, survey, &BUILD).unwrap();
    let mut text = String::new();
    ZlibDecoder::new(bytes.as_slice())
        .read_to_string(&mut text)
        .unwrap();
    (
        serde_json::from_str(&text).unwrap(),
        serde_json::from_str(&text).unwrap(),
    )
}

const SHOP: [(&str, &str); 3] = [
    ("pyproject.toml", "[project]\nrequires-python = '>=3.11'\n"),
    ("src/app/__init__.py", "import os\nfrom . import sub\n"),
    ("src/app/sub.py", "def (:\n"),
];

#[test]
fn linked_reply_names_excluded_tests_but_keeps_production_names() {
    let tree = Tree::new(&[
        ("src/app/latest.py", ""),
        ("src/app/test_api.py", ""),
        ("src/app/tests/helper.py", ""),
    ]);
    let mut request = request(&tree.path());
    request.scope.exclude_test_sources = Some(true);
    let prepared = Prepared::of(&request).unwrap();
    let survey = crate::survey::survey(&prepared).unwrap();
    let reply = typed(&prepared, survey, &BUILD).unwrap();
    assert_eq!(
        reply
            .observations()
            .excluded_sources
            .iter()
            .map(|file| {
                (
                    file.path.as_str(),
                    file.module.as_ref().map(|name| name.as_str()),
                )
            })
            .collect::<Vec<_>>(),
        [
            ("src/app/test_api.py", Some("app.test_api")),
            ("src/app/tests/helper.py", Some("app.tests.helper")),
        ]
    );
    assert_eq!(
        reply.observations().coverage.selected_files,
        ["src/app/latest.py"]
    );
}

#[test]
fn test_scope_is_explicit_and_crossing_into_it_is_unknown() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/client.py", "import app.test_api\n"),
        ("src/app/test_api.py", ""),
    ]);
    let mut request = request(&tree.path());
    let prepared = Prepared::of(&request).unwrap();
    let included = typed(&prepared, crate::survey::survey(&prepared).unwrap(), &BUILD).unwrap();
    assert!(included.observations().excluded_sources.is_empty());
    assert!(included
        .observations()
        .coverage
        .selected_files
        .contains(&"src/app/test_api.py".into()));

    request.scope.exclude_test_sources = Some(true);
    let prepared = Prepared::of(&request).unwrap();
    let excluded = typed(&prepared, crate::survey::survey(&prepared).unwrap(), &BUILD).unwrap();
    assert_eq!(excluded.observations().excluded_sources.len(), 1);
    assert_eq!(
        excluded.observations().excluded_sources[0].path,
        "src/app/test_api.py"
    );
    assert!(!excluded.observations().coverage.full_scope);
    assert!(excluded
        .observations()
        .coverage
        .gaps
        .iter()
        .any(|gap| gap.title.contains("excluded test")));
}

#[test]
fn the_reply_declares_only_the_sections_of_the_import_survey() {
    let (reply, _) = decoded(&SHOP);
    let capabilities = &reply.observations().capabilities;
    let sections: Vec<&str> = capabilities
        .sections
        .iter()
        .map(|name| name.as_str())
        .collect();
    assert_eq!(sections, SURVEY_SECTIONS);
    assert!(capabilities.resolution_features.is_empty());
    let names: Vec<&str> = capabilities
        .constructs
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "assert",
            "broad_except",
            "dunder_dict",
            "vars",
            "string_literal_compare",
            "getattr",
            "any_annotation",
            "dynamic_import",
            "cast",
            "type_ignore",
            "placeholder_body",
            "hasattr",
            "setattr",
            "delattr",
            "eval",
            "exec"
        ]
    );
    assert!(capabilities
        .constructs
        .iter()
        .take(6)
        .all(|item| item.status == archkeel_facts::envelope::ConstructSupport::Supported));
    assert_eq!(
        capabilities.constructs[6].status,
        archkeel_facts::envelope::ConstructSupport::Decided
    );
    // #1537: the run states a construct of a module `supported`; the module carries the gap.
    assert_eq!(
        capabilities.constructs[7].status,
        archkeel_facts::envelope::ConstructSupport::Supported
    );
    assert_eq!(
        capabilities.constructs[8].status,
        archkeel_facts::envelope::ConstructSupport::Supported
    );
    assert_eq!(
        capabilities.constructs[9].status,
        archkeel_facts::envelope::ConstructSupport::Supported
    );
    assert_eq!(
        capabilities.constructs[10].status,
        archkeel_facts::envelope::ConstructSupport::Partial
    );
    let written: Vec<&str> = reply
        .observations()
        .sections
        .iter()
        .map(|item| item.name())
        .collect();
    assert_eq!(written, SURVEY_SECTIONS);
}

#[test]
fn the_reply_has_protocol_15_and_echoes_the_interpreter() {
    let (reply, _) = decoded(&SHOP);
    assert_eq!(reply.protocol_version, ProtocolVersion::V15);
    let validation = &reply.observations().validation;
    assert_eq!(validation.standard_library, "archkeel-python-analyzer@3.12");
    let runtime = &reply.observations().runtime;
    assert_eq!(runtime.name, "python");
    assert_eq!(runtime.version, "3.12.10");
    assert_eq!(runtime.required.as_deref(), Some(">=3.11"));
    assert_eq!(runtime.requirement_state, RequirementState::Declared);
    let adapter = &reply.observations().adapter;
    assert_eq!(adapter.name, "archkeel-python-analyzer");
    assert_eq!(
        (adapter.version.as_str(), adapter.code_digest.as_str()),
        (BUILD.version, BUILD.code_digest)
    );
}

#[test]
fn the_validation_table_admits_written_any_annotations() {
    use archkeel_facts::envelope::ConstructSupport;
    let table = validation("3.12");
    let entries: Vec<_> = table
        .registered
        .iter()
        .flat_map(|set| &set.constructs)
        .filter(|entry| entry.name == "any_annotation")
        .collect();
    assert_eq!(entries.len(), 6);
    assert!(entries
        .iter()
        .all(|entry| entry.statuses == [ConstructSupport::Partial, ConstructSupport::Decided]));
}

#[test]
fn a_failure_is_a_gap_and_the_coverage_is_partial() {
    let (reply, _) = decoded(&SHOP);
    let coverage = &reply.observations().coverage;
    assert!(!coverage.full_scope);
    assert_eq!((coverage.files_read, coverage.files_parsed), (2, 1));
    assert_eq!(coverage.gaps.len(), 1);
    assert_eq!(coverage.gaps[0].subjects, ["src/app/sub.py"]);
}

#[test]
fn the_source_digest_is_the_digest_of_the_python_collector() {
    let tree = Tree::new(&SHOP);
    let mut source_tree = SourceTree::new(&tree.path());
    let selected = vec![
        "src/app/__init__.py".to_owned(),
        "src/app/sub.py".to_owned(),
    ];
    let (_, expected) = inputs::inputs(&mut source_tree, &selected, &[], inputs::PYPROJECT);
    let (reply, _) = decoded(&SHOP);
    assert_eq!(reply.observations().source.source_digest, expected);
    assert_eq!(reply.observations().source.scope, ["src/**"]);
}

#[test]
fn the_lists_of_the_collection_phase_are_empty() {
    let (_, raw) = decoded(&SHOP);
    let facts = &raw["facts"];
    for key in [
        "uncertain_reexports",
        "type_shapes",
        "candidate_evidence",
        "provider_bindings",
    ] {
        assert_eq!(facts[key], json!([]), "{key}");
    }
    assert_eq!(facts["state"], json!({"classes": [], "functions": []}));
    assert_eq!(raw["provider_sources"], json!([]));
}

#[test]
fn a_coverage_that_the_stream_cannot_write_is_no_reply() {
    let tree = Tree::new(&SHOP);
    let request = request(&tree.path());
    let prepared = Prepared::of(&request).unwrap();
    let mut survey = crate::survey::survey(&prepared).unwrap();
    survey.coverage.full_scope = true;
    let refused = reply(&prepared, survey, &BUILD).unwrap_err();
    assert_eq!(
        refused,
        "the coverage of the reply differs from the coverage of the survey"
    );
}

#[test]
fn a_changed_console_manifest_refuses_the_reply() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", "def main(): pass\n"),
        ("pyproject.toml", "[project.scripts]\ntool = 'app:main'\n"),
    ]);
    let request = request(&tree.path());
    let prepared = Prepared::of(&request).unwrap();
    let survey = crate::survey::survey(&prepared).unwrap();
    std::fs::write(tree.root.join("pyproject.toml"), "[project]\n").unwrap();
    let error = typed(&prepared, survey, &BUILD).unwrap_err();
    assert_eq!(error, "the source changed during the scan: pyproject.toml");
}

#[test]
fn console_evidence_does_not_survive_the_reply_codec() {
    fn keys(reply: &Reply) -> Vec<&str> {
        reply
            .observations()
            .sections
            .iter()
            .flat_map(|section| match section {
                archkeel_facts::Section::Symbols(records) => records.as_slice(),
                _ => &[],
            })
            .filter_map(|record| match record.payload() {
                archkeel_facts::SymbolFact::Function(data) => Some(&data.console_scripts),
                _ => None,
            })
            .flatten()
            .filter_map(|entry| entry.key.as_deref())
            .collect()
    }
    let tree = Tree::new(&[
        ("src/app/__init__.py", "def main(): pass\n"),
        ("pyproject.toml", "[project.scripts]\ntool = 'app:main'\n"),
    ]);
    let request = request(&tree.path());
    let prepared = Prepared::of(&request).unwrap();
    let live = typed(&prepared, crate::survey::survey(&prepared).unwrap(), &BUILD).unwrap();
    assert_eq!(keys(&live), ["project.scripts.tool"]);
    let saved = serde_json::from_slice(&serde_json::to_vec(&live).unwrap()).unwrap();
    assert!(keys(&saved).is_empty());
}

#[test]
fn a_file_that_changes_after_its_parse_gives_no_reply() {
    let tree = Tree::new(&[("src/app/__init__.py", ""), ("src/app/a.py", "import os\n")]);
    let request = request(&tree.path());
    let prepared = Prepared::of(&request).unwrap();
    let survey = crate::survey::survey(&prepared).unwrap();
    std::fs::write(tree.root.join("src/app/a.py"), "import app\n").unwrap();
    let error = typed(&prepared, survey, &BUILD).unwrap_err();
    assert_eq!(error, "the source changed during the scan: src/app/a.py");
}

#[test]
fn both_scans_agree_on_plain_tests_and_only_code_adds_pytest_markers() {
    let tree = Tree::new(&[
        ("src/app/tests/helpers.py", "def test_helper(): pass\n"),
        ("src/app/logic_test.py", "def test_plain(): pass\n"),
        (
            "src/app/test_disabled.py",
            "__test__ = False\nclass TestDisabled:\n    def test_disabled(self): pass\n",
        ),
        (
            "src/app/test_shadow.py",
            "import pytest\npytest = fake\n@pytest.mark.anyio\ndef test_shadow(): pass\n",
        ),
        (
            "src/app/test_replaced.py",
            "import pytest\npytest.mark = fake\n@pytest.mark.anyio\ndef test_replaced(): pass\n",
        ),
        (
            "src/app/test_api.py",
            r#"import pytest as pt
from pytest import mark as marks
@pt.mark.anyio
@pt.mark.parametrize("value", [1])
def test_marked(value):
    helper(value)

@marks.skip(reason="probe")
def test_alias():
    helper(0)

@pt.mark.custom
def test_custom():
    helper(0)

@pt.mark.__getattr__
def test_private_marker():
    helper(0)

@pt.mark.skipif(factory)
def test_callable_argument():
    helper(0)

@wrapper
@pt.mark.anyio
def test_wrapped():
    helper(0)

class TestAPI:
    def test_method(self):
        helper(0)

    @pt.mark.anyio
    def test_marked_method(self):
        helper(0)

    @wrapper
    @marks.custom
    def test_wrapped_method(self):
        helper(0)

class TestShadow:
    pt = fake

    @pt.mark.anyio
    def test_shadowed_method(self):
        helper(0)

class TestWithConstructor:
    def __init__(self): pass
    def test_not_collected(self): pass

class Helper:
    def test_not_collected(self): pass
"#,
        ),
    ]);
    let mut request = request(&tree.path());
    for code_index in [false, true] {
        request.resolver.code_index = code_index;
        let prepared = Prepared::of(&request).unwrap();
        let reply = crate::survey::survey(&prepared).unwrap();
        let mut names: Vec<_> = reply
            .symbols
            .iter()
            .filter_map(|row| match row.payload() {
                SymbolFact::Function(data) | SymbolFact::Method(data)
                    if data.is_test == Some(true) =>
                {
                    Some(data.name.as_str())
                }
                _ => None,
            })
            .collect();
        let mut expected = vec!["test_method", "test_plain"];
        if code_index {
            expected.extend([
                "test_alias",
                "test_custom",
                "test_marked",
                "test_marked_method",
            ]);
        }
        expected.sort_unstable();
        names.sort_unstable();
        assert_eq!(names, expected);
        assert!(reply
            .symbols
            .iter()
            .any(|row| matches!(row.payload(), SymbolFact::Function(data)
                if data.name == "test_helper" && data.is_test.is_none())));
        assert_marker_body(&reply, "test_marked", code_index);
        assert_marker_body(&reply, "test_marked_method", code_index);
    }
}

fn assert_marker_body(reply: &crate::survey::Survey, name: &str, code_index: bool) {
    let marked_definition = reply.symbols.iter().find(|row| {
        row.title == name
            && matches!(
                row.payload(),
                SymbolFact::Function(_) | SymbolFact::Method(_)
            )
    });
    let Some(definition) = marked_definition else {
        assert!(!code_index, "{name} definition");
        return;
    };
    assert!(code_index, "{name} definition");
    let source = archkeel_facts::nullable::Nullable::Value(definition.fact_id().clone());
    assert!(
        reply
            .calls
            .iter()
            .any(|row| row.payload().data().source_definition_id == source),
        "{name} body"
    );
}
