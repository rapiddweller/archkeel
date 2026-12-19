// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Python source navigation evidence, binding and archive controls.

use super::*;
use archkeel_facts::FactData;

#[test]
fn navigation_to_a_decorated_function_is_incomplete_without_a_definition_record() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        (
            "src/app/api.py",
            "from contextlib import contextmanager\n@contextmanager\ndef lease():\n    yield\n",
        ),
        (
            "src/app/client.py",
            "from app.api import lease\ndef run(): return lease()\n",
        ),
    ]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (reply, coverage) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        true,
        &[],
        None,
    )
    .unwrap();
    assert!(!reply
        .facts
        .source_call_candidates
        .iter()
        .any(|candidate| candidate.target == "app.api.lease"));
    assert_eq!(coverage, archkeel_facts::envelope::CollectionState::Partial);
    assert!(archkeel_admission::ingest_typed(reply).is_ok());
}

fn reject_forged_navigation(forged: Reply) {
    assert_eq!(
        archkeel_admission::ingest_typed(forged.clone())
            .err()
            .as_deref(),
        Some("invalid source navigation evidence")
    );
    let mut archived = serde_json::to_value(&forged).unwrap();
    archived["facts"]["source_call_candidates"] =
        serde_json::to_value(&forged.facts.source_call_candidates).unwrap();
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &archived).unwrap();
    assert!(archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20).is_err());
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one typed reply supplies the real call and declaration IDs for each forgery"
)]
fn navigation_candidates_must_cite_existing_locations() {
    let tree = Tree::new(&[
        (
            "src/app/service.py",
            "class Output: pass\nclass Other: pass\n\
             def run(): return Output()\ndef unrelated(): return Other()\n",
        ),
        (
            "src/app/unrelated.py",
            "class Output: pass\ndef use(): return Output()\n",
        ),
    ]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (original, _) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        true,
        &[],
        None,
    )
    .unwrap();
    let output = original
        .facts
        .source_call_candidates
        .iter()
        .position(|candidate| candidate.target == "app.service.Output")
        .unwrap();
    let other_candidate = original
        .facts
        .source_call_candidates
        .iter()
        .find(|candidate| candidate.target == "app.service.Other")
        .unwrap();
    let other = other_candidate.declaration_evidence.clone();
    let other_call = other_candidate.call_evidence.clone();
    let written = &original.facts.source_call_candidates[output];
    assert!(original.facts.sections.iter().any(|section| {
        matches!(section, archkeel_facts::Section::Calls(rows) if rows.iter().any(|row| {
            row.fact_id() == &written.call_id
                && matches!(row.payload(), archkeel_facts::CallFact::Calls(call)
                    if call.targets.contains(&written.target))
        }))
    }));
    assert!(archkeel_admission::ingest_typed(original.clone()).is_ok());
    let unrelated = original
        .facts
        .evidence
        .iter()
        .find(|evidence| evidence.file == "src/app/unrelated.py")
        .unwrap()
        .id
        .clone();
    for wrong in [
        archkeel_facts::ids::EvidenceId::new("EVD-missing"),
        unrelated,
    ] {
        for call in [true, false] {
            let mut forged = original.clone();
            let candidate = &mut forged.facts.source_call_candidates[output];
            if call {
                candidate.call_evidence = wrong.clone();
            } else {
                candidate.declaration_evidence = wrong.clone();
            }
            reject_forged_navigation(forged);
        }
    }
    let file_evidence = original
        .facts
        .files
        .iter()
        .find(|file| file.rel_path == "src/app/service.py")
        .unwrap()
        .evidence_id
        .clone();
    for (call, wrong) in [(true, file_evidence), (false, other.clone())] {
        let mut forged = original.clone();
        let candidate = &mut forged.facts.source_call_candidates[output];
        if call {
            candidate.call_evidence = wrong;
        } else {
            candidate.declaration_evidence = wrong;
        }
        reject_forged_navigation(forged);
    }
    let mut forged = original.clone();
    forged.facts.source_call_candidates[output].call_evidence = other_call;
    reject_forged_navigation(forged);
    let mut forged = original.clone();
    let candidate = &mut forged.facts.source_call_candidates[output];
    candidate.target = "app.service.Other".to_owned();
    candidate.declaration_evidence = other;
    reject_forged_navigation(forged);
    let mut forged = original.clone();
    let other = original
        .facts
        .source_call_candidates
        .iter()
        .find(|candidate| candidate.target == "app.service.Other")
        .unwrap();
    let candidate = &mut forged.facts.source_call_candidates[output];
    candidate.target = other.target.clone();
    candidate.declaration_id = other.declaration_id.clone();
    candidate.declaration_evidence = other.declaration_evidence.clone();
    assert_eq!(
        crate::run::check(&forged.facts).err().as_deref(),
        Some("invalid source navigation binding")
    );
    let mut forged = original.clone();
    let candidate = &mut forged.facts.source_call_candidates[output];
    candidate.target_module = "app.unrelated".to_owned();
    candidate.target = "app.unrelated.Output".to_owned();
    candidate.declaration_evidence = original
        .facts
        .source_call_candidates
        .iter()
        .find(|candidate| candidate.target == "app.unrelated.Output")
        .unwrap()
        .declaration_evidence
        .clone();
    reject_forged_navigation(forged);
}

#[test]
fn imported_class_navigation_survives_typed_and_saved_validation() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/api.py", "class Output: pass\n"),
        (
            "src/app/client.py",
            "from app.api import Output as Result\ndef run(): return Result()\n",
        ),
        (
            "src/app/attribute.py",
            "from app import api as endpoint\ndef run(): return endpoint.Output()\n",
        ),
    ]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (reply, _) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        true,
        &[],
        None,
    )
    .unwrap();
    assert!(reply.facts.source_call_candidates.iter().any(|candidate| {
        candidate.target == "app.api.Output" && candidate.expression == "Result"
    }));
    assert!(reply.facts.source_call_candidates.iter().any(|candidate| {
        candidate.target == "app.api.Output" && candidate.expression == "endpoint.Output"
    }));
    assert!(archkeel_admission::ingest_typed(reply.clone()).is_ok());
    let mut reply = reply;
    reply.facts.coverage.scope_states = Some(archkeel_facts::envelope::ScopeStates {
        source: archkeel_facts::envelope::CollectionState::Complete,
        windows: archkeel_facts::envelope::CollectionState::NotRequested,
        source_calls: archkeel_facts::envelope::CollectionState::Complete,
    });
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &reply).unwrap();
    let saved = archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert_eq!(
        saved.facts().source_call_candidates.len(),
        reply.facts.source_call_candidates.len()
    );
    assert!(saved
        .facts()
        .source_call_candidates
        .iter()
        .all(|candidate| {
            candidate.trust == archkeel_facts::nested::NavigationTrust::Unverified
        }));
    assert_eq!(
        saved.facts().coverage.scope_states.unwrap().source_calls,
        archkeel_facts::envelope::CollectionState::Partial
    );
}

fn import_id(
    facts: &archkeel_facts::envelope::Facts,
    binding: &str,
) -> archkeel_facts::ids::FactId {
    facts
        .sections
        .iter()
        .filter_map(|section| match section {
            archkeel_facts::Section::Imports(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .find(|row| row.payload().data().binding.as_deref() == Some(binding))
        .unwrap()
        .fact_id()
        .clone()
}

#[test]
fn a_real_import_id_cannot_be_substituted_for_another_alias_of_the_same_class() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/api.py", "class Output: pass\n"),
        (
            "src/app/client.py",
            "from app.api import Output as First\nfrom app.api import Output as Second\n\
             def run():\n    First()\n    Second()\n",
        ),
    ]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (original, _) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        true,
        &[],
        None,
    )
    .unwrap();
    let candidates = &original.facts.source_call_candidates;
    let first = candidates
        .iter()
        .position(|row| row.expression == "First")
        .unwrap();
    assert!(matches!(
        &candidates[first].binding,
        archkeel_facts::nested::NavigationBinding::Analyzer { .. }
    ));
    assert!(candidates.iter().any(|row| {
        row.expression == "Second"
            && matches!(
                &row.binding,
                archkeel_facts::nested::NavigationBinding::Analyzer { .. }
            )
    }));
    let import_id = import_id(&original.facts, "Second");
    assert!(crate::run::check(&original.facts).is_ok());
    let mut forged = original.clone();
    forged.facts.source_call_candidates[first].binding =
        archkeel_facts::nested::NavigationBinding::Import { import_id };
    assert_eq!(
        crate::run::check(&forged.facts).err().as_deref(),
        Some("invalid source navigation binding")
    );
    let mut bad_producer = original.clone();
    bad_producer.facts.source_call_candidates[first].binding =
        archkeel_facts::nested::NavigationBinding::Analyzer {
            producer: "untrusted".to_owned(),
        };
    assert_eq!(
        crate::run::check(&bad_producer.facts).err().as_deref(),
        Some("invalid source navigation binding")
    );
    let mut saved = original;
    saved.facts.coverage.scope_states = Some(archkeel_facts::envelope::ScopeStates {
        source: archkeel_facts::envelope::CollectionState::Complete,
        windows: archkeel_facts::envelope::CollectionState::NotRequested,
        source_calls: archkeel_facts::envelope::CollectionState::Complete,
    });
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &saved).unwrap();
    let archived = archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert!(archived
        .facts()
        .source_call_candidates
        .iter()
        .all(|candidate| {
            candidate.trust == archkeel_facts::nested::NavigationTrust::Unverified
        }));
    assert_eq!(
        archived.facts().coverage.scope_states.unwrap().source_calls,
        archkeel_facts::envelope::CollectionState::Partial
    );
    forged.facts.coverage.scope_states = saved.facts.coverage.scope_states;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &forged).unwrap();
    let archived = archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert_eq!(
        crate::run::check(archived.facts()).err().as_deref(),
        Some("invalid source navigation binding")
    );
}

#[test]
fn a_qualified_call_cannot_borrow_the_other_import_site() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/api.py", "class Output: pass\n"),
        (
            "src/app/client.py",
            "from app import api as endpoint\nfrom app import api as gateway\n\
             def run():\n    endpoint.Output()\n    gateway.Output()\n",
        ),
    ]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (original, _) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        true,
        &[],
        None,
    )
    .unwrap();
    let first = original
        .facts
        .source_call_candidates
        .iter()
        .position(|candidate| candidate.expression == "endpoint.Output")
        .unwrap();
    let second_import = import_id(&original.facts, "gateway");
    assert!(original.facts.source_call_candidates.iter().any(|c| {
        c.expression == "gateway.Output"
            && matches!(
                &c.binding,
                archkeel_facts::nested::NavigationBinding::Analyzer { .. }
            )
    }));
    assert!(crate::run::check(&original.facts).is_ok());
    let mut forged = original.clone();
    forged.facts.source_call_candidates[first].binding =
        archkeel_facts::nested::NavigationBinding::Import {
            import_id: second_import,
        };
    assert_eq!(
        crate::run::check(&forged.facts).err().as_deref(),
        Some("invalid source navigation binding")
    );
}

#[test]
fn a_same_named_method_in_another_class_is_not_the_binding() {
    let tree = Tree::new(&[(
        "src/app/service.py",
        "class A:\n    def draw(self): pass\n    def run(self): self.draw()\n\
         class B:\n    def draw(self): pass\n    def run(self): self.draw()\n",
    )]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (original, _) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        true,
        &[],
        None,
    )
    .unwrap();
    let candidates = &original.facts.source_call_candidates;
    let a = candidates
        .iter()
        .position(|c| c.target == "app.service.A.draw")
        .unwrap();
    let b = candidates
        .iter()
        .find(|c| c.target == "app.service.B.draw")
        .unwrap();
    assert_ne!(candidates[a].call_id, b.call_id);
    assert_ne!(candidates[a].declaration_id, b.declaration_id);
    let class = |candidate: &archkeel_facts::envelope::SourceCallCandidate| match &candidate.binding
    {
        archkeel_facts::nested::NavigationBinding::Receiver { class_id } => Some(class_id.clone()),
        _ => None,
    };
    let a_class = class(&candidates[a]);
    let b_class = class(b);
    assert!(a_class.is_some());
    assert!(b_class.is_some());
    assert_ne!(a_class, b_class);
    assert!(crate::run::check(&original.facts).is_ok());
    let mut forged = original.clone();
    forged.facts.source_call_candidates[a].target = b.target.clone();
    forged.facts.source_call_candidates[a].declaration_id = b.declaration_id.clone();
    forged.facts.source_call_candidates[a].declaration_evidence = b.declaration_evidence.clone();
    assert_eq!(
        crate::run::check(&forged.facts).err().as_deref(),
        Some("invalid source navigation binding")
    );
    let mut archived = serde_json::to_value(&forged).unwrap();
    archived["facts"]["source_call_candidates"] =
        serde_json::to_value(&forged.facts.source_call_candidates).unwrap();
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &archived).unwrap();
    let saved = archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert!(saved
        .facts()
        .source_call_candidates
        .iter()
        .all(|candidate| {
            candidate.trust == archkeel_facts::nested::NavigationTrust::Unverified
        }));
    assert_eq!(
        crate::run::check(saved.facts()).err().as_deref(),
        Some("invalid source navigation binding")
    );
}

#[test]
fn a_receiver_call_cannot_borrow_another_method_of_the_same_class() {
    let tree = Tree::new(&[(
        "src/app/service.py",
        "class A:\n    def draw(self): pass\n    def erase(self): pass\n    def run(self): self.draw()\n",
    )]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (original, _) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        true,
        &[],
        None,
    )
    .unwrap();
    let candidates = &original.facts.source_call_candidates;
    let draw = candidates
        .iter()
        .position(|candidate| candidate.target == "app.service.A.draw")
        .unwrap();
    let erase = original
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            archkeel_facts::Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .find(|row| row.payload().fields().qualified_name == Some("app.service.A.erase"))
        .unwrap();
    let declaration_evidence = erase.evidence_ids[0].clone();
    assert!(crate::run::check(&original.facts).is_ok());
    let mut forged = original.clone();
    forged.facts.source_call_candidates[draw].target = "app.service.A.erase".to_owned();
    forged.facts.source_call_candidates[draw].declaration_id = erase.fact_id().clone();
    forged.facts.source_call_candidates[draw].declaration_evidence = declaration_evidence;
    assert!(archkeel_admission::ingest_typed(forged.clone()).is_ok());
    assert_eq!(
        crate::run::check(&forged.facts).err().as_deref(),
        Some("invalid source navigation binding")
    );
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &forged).unwrap();
    let saved = archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert_eq!(
        crate::run::check(saved.facts()).err().as_deref(),
        Some("invalid source navigation binding")
    );
}
