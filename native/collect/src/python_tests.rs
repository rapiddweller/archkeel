// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `scan` binds a Python reply to the snapshot before the model reads it (AD-450). Each
// planted difference between the reply and the files refuses the reply.

use std::fs;
use std::time::Duration;

use archkeel_facts::envelope::{Profile, Reply};
use archkeel_snapshot::test_tree::Tree;
use serde_json::json;

use super::*;
use crate::Prepared;

/// The canonical root of a tree, as the composition requires it.
fn root(tree: &Tree) -> Root {
    let path = fs::canonicalize(&tree.root).unwrap();
    Root::of(path.to_str().unwrap()).unwrap()
}

fn request(tree: &Tree) -> String {
    json!({
        "protocol_version": "10.0.0",
        "snapshot": {"root": tree.path(), "git_head": "a".repeat(40), "dirty": false},
        "scope": {"roots": ["src"], "namespace": "app", "exclude_test_sources": false},
        "resolver": {"language": "python", "phase": "imports"},
    })
    .to_string()
}

fn reply(tree: &Tree) -> Reply {
    crate::run::reply_of(Profile::Python, request(tree).as_bytes()).unwrap()
}

fn project() -> Tree {
    Tree::new(&[
        (
            "pyproject.toml",
            "[project]\nrequires-python = \">=3.11\"\n",
        ),
        ("src/app/__init__.py", ""),
        (
            "src/app/client.py",
            "import app.service\nimport requests\nimport os\n",
        ),
        ("src/app/service.py", "VALUE = 1\n"),
    ])
}

#[test]
fn direct_calls_need_the_live_links_to_the_caller_and_provider() {
    use archkeel_facts::envelope::Target;

    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/service.py", "def sink():\n    return 1\n"),
        (
            "src/app/client.py",
            "from app.service import sink\n\ndef run():\n    return sink()\n",
        ),
    ]);
    let original = reply(&tree);
    let witnesses = original.facts.direct_calls.as_ref().unwrap();
    assert_eq!(witnesses.len(), 1);
    assert!(archkeel_store::ingest_typed(original.clone()).is_ok());

    let mut forged = original.clone();
    forged.facts.direct_calls.as_mut().unwrap()[0].2 = None;
    assert_eq!(
        archkeel_store::ingest_typed(forged).err().as_deref(),
        Some("invalid direct-call witness")
    );

    let mut unresolved = original.clone();
    let import = witnesses[0].2.as_ref().unwrap();
    let target = unresolved
        .facts
        .imports
        .iter_mut()
        .find(|target| matches!(target, Target::Local { import_id, .. } if import_id == import))
        .unwrap();
    *target = Target::Unresolved {
        import_id: import.clone(),
        specifier: "app.service".to_owned(),
        reason: "missing provider resolution".to_owned(),
    };
    assert_eq!(
        archkeel_store::ingest_typed(unresolved).err().as_deref(),
        Some("invalid direct-call witness")
    );

    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &original).unwrap();
    let saved = archkeel_store::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert!(!saved.linked());
    assert_eq!(saved.reply().facts.direct_calls.as_ref(), Some(witnesses));

    let mut archived = serde_json::to_value(&original).unwrap();
    archived["facts"]["direct_calls"][0][1] = json!("SYM-forged");
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &archived).unwrap();
    assert_eq!(
        archkeel_store::ingest_reply(&encoder.finish().unwrap(), 1 << 20)
            .err()
            .as_deref(),
        Some("invalid direct-call witness")
    );
}

#[test]
fn navigation_candidates_must_cite_existing_locations() {
    let tree = Tree::new(&[(
        "src/app/service.py",
        "class Output: pass\ndef run(): return Output()\n",
    )]);
    let request: archkeel_facts::request::Request = serde_json::from_str(&request(&tree)).unwrap();
    let (original, _) = archkeel_python_collector::typed_reply_with_navigation(
        &request.python().unwrap(),
        &archkeel_python_collector::BUILD,
        true,
    )
    .unwrap();
    assert!(!original.facts.source_call_candidates.is_empty());
    assert!(archkeel_store::ingest_typed(original.clone()).is_ok());
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &original).unwrap();
    let saved = archkeel_store::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert_eq!(
        saved.reply().facts.source_call_candidates,
        original.facts.source_call_candidates
    );
    for call in [true, false] {
        let mut forged = original.clone();
        let candidate = &mut forged.facts.source_call_candidates[0];
        if call {
            candidate.call_evidence = archkeel_facts::ids::EvidenceId::new("EVD-missing");
        } else {
            candidate.declaration_evidence = archkeel_facts::ids::EvidenceId::new("EVD-missing");
        }
        assert_eq!(
            archkeel_store::ingest_typed(forged.clone())
                .err()
                .as_deref(),
            Some("dangling source navigation evidence")
        );
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        serde_json::to_writer(&mut encoder, &forged).unwrap();
        assert_eq!(
            archkeel_store::ingest_reply(&encoder.finish().unwrap(), 1 << 20)
                .err()
                .as_deref(),
            Some("dangling source navigation evidence")
        );
    }
}

#[test]
fn a_shop_direct_call_needs_its_binding_and_not_whole_scan_coverage() {
    use archkeel_facts::envelope::CollectionState;
    use archkeel_facts::{CallFact, Section};

    let root = crate::tests::repository("F-architecture");
    let scan = || {
        let identity = crate::tests::identity(root.to_str().unwrap());
        let clock = None::<&fn() -> Duration>;
        Prepared::prepare(&identity, Some(1 << 26), clock, true)
            .unwrap()
            .collect(clock, true)
            .unwrap()
    };
    let clean = scan();
    let clean = &clean.reply.reply().facts;
    assert!(clean.coverage.full_scope);
    let site = "SITE-6c685729409452dc";
    let baseline = clean
        .direct_calls
        .as_ref()
        .unwrap()
        .iter()
        .find(|(id, _, _)| id.as_str() == site)
        .unwrap();
    assert_eq!(baseline.1.as_str(), "SYM-e60a6e92f1cb6791");

    let entities = root.join("shop/model/entities.py");
    let text = fs::read_to_string(&entities).unwrap();
    fs::write(&entities, format!("{text}value = eval(\"1\")\n")).unwrap();
    let partial_reply = scan();
    let partial = &partial_reply.reply.reply().facts;
    assert!(!partial.coverage.full_scope);
    let states = partial.coverage.scope_states.unwrap();
    assert_eq!(states.source, CollectionState::Partial);
    assert_eq!(states.source_calls, CollectionState::Complete);
    assert!(partial.coverage.gaps.iter().any(|gap| {
        gap.data
            .data()
            .runtime_site
            .as_ref()
            .is_some_and(|site| site.path == "shop/model/entities.py")
    }));
    assert!(partial.direct_calls.as_ref().unwrap().contains(baseline));
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, partial_reply.reply.reply()).unwrap();
    let saved = archkeel_store::ingest_reply(&encoder.finish().unwrap(), 1 << 22).unwrap();
    assert!(!saved.reply().facts.coverage.full_scope);
    assert!(saved
        .reply()
        .facts
        .direct_calls
        .as_ref()
        .unwrap()
        .contains(baseline));
    assert!(partial.sections.iter().any(|section| {
        matches!(section, Section::Calls(rows) if rows.iter().any(|row| {
            row.id.as_str() == site && matches!(&row.data, CallFact::Calls(call) if call.expression == "read_option"
                && call.targets == ["shop.app.catalog.read_option"]
                && row.evidence_ids.iter().any(|id| id.as_str() == "EVD-72b6050eb4f2c075"))
        }))
    }));

    let orders = root.join("shop/app/orders.py");
    let text = fs::read_to_string(&orders).unwrap();
    fs::write(
        &orders,
        text.replace(
            "def read_catalog_option() -> str:",
            "def read_catalog_option(read_option) -> str:",
        ),
    )
    .unwrap();
    let opaque = scan();
    let opaque = &opaque.reply.reply().facts;
    let call = opaque.sections.iter().find_map(|section| {
        let Section::Calls(rows) = section else { return None };
        rows.iter().find(|row| matches!(&row.data, CallFact::Calls(call) if
            call.expression == "read_option" && call.source_scope == "shop.app.orders.read_catalog_option"
            && call.targets.is_empty()))
    }).unwrap();
    assert!(!call.evidence_ids.is_empty());
    assert!(opaque
        .direct_calls
        .as_ref()
        .unwrap()
        .iter()
        .all(|(id, _, _)| id != &call.id));

    fs::write(root.join("shop/model/broken.py"), "def broken(\n").unwrap();
    let text = fs::read_to_string(&orders).unwrap();
    fs::write(&orders, format!(
        "{text}\n\nclass Worker:\n    def run(self):\n        return 1\n\n    def start(self):\n        return self.run()\n",
    )).unwrap();
    let unread = scan();
    let unread = &unread.reply.reply().facts;
    assert_eq!(
        unread.coverage.scope_states.unwrap().source_calls,
        CollectionState::Partial,
    );
    assert!(unread.source_call_candidates.iter().any(|call| {
        call.expression == "self.run" && call.target == "shop.app.orders.Worker.run"
    }));
}

#[test]
fn a_reply_of_the_snapshot_is_bound_to_it() {
    let tree = project();
    let root = root(&tree);
    let reply = reply(&tree);
    assert_eq!(reply.facts.runtime.version, "3.11.0");
    assert_eq!(
        reply.facts.runtime.target_source,
        Some(archkeel_facts::envelope::TargetSource::Requirement)
    );
    assert!(reply.facts.inputs.len() >= 4, "{:?}", reply.facts.inputs);
    assert_eq!(bound(&root, &reply), Ok(()));
}

#[test]
fn a_constructed_receiver_keeps_its_written_call_without_a_runtime_target() {
    use archkeel_facts::{CallFact, Section};

    let tree = Tree::new(&[
        ("pyproject.toml", "[project]\nrequires-python = \">=3.11\"\n"),
        ("src/app/__init__.py", ""),
        ("src/app/service.py", "class Store:\n    def page(self):\n        return 1\n"),
        ("src/app/client.py", "from app.service import Store\n\ndef run():\n    store = Store()\n    return store.page()\n"),
    ]);
    let reply = reply(&tree);
    let call = reply
        .facts
        .sections
        .iter()
        .flat_map(|section| match section {
            Section::Calls(calls) => calls.as_slice(),
            _ => &[],
        })
        .find_map(|row| match &row.data {
            CallFact::Calls(data) if data.expression == "store.page" => Some((row, data)),
            _ => None,
        })
        .expect("written call");
    assert_eq!(call.1.source_scope, "app.client.run");
    assert!(call.1.targets.is_empty());
    assert!(!call.0.evidence_ids.is_empty());
    assert!(reply
        .facts
        .direct_calls
        .as_ref()
        .unwrap()
        .iter()
        .all(|(id, _, _)| id != &call.0.id));
    assert!(archkeel_store::ingest_typed(reply).is_ok());
}

#[test]
fn incomplete_collection_keeps_ambiguous_sites_in_a_saved_reply() {
    use archkeel_facts::envelope::CollectionState;
    use flate2::write::ZlibEncoder;

    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/broken.py", "def broken(\n"),
        (
            "src/app/run.py",
            "def run(code):\n    eval(code)\n    eval(code)\n",
        ),
    ]);
    let live = crate::run::collect(Profile::Python, request(&tree).as_bytes()).unwrap();
    assert!(live.linked());
    let facts = &live.reply().facts;
    let states = facts.coverage.scope_states.unwrap();
    assert_eq!(states.windows, CollectionState::Partial);
    assert_eq!(states.source_calls, CollectionState::NotRequested);
    let sites: Vec<_> = facts
        .coverage
        .gaps
        .iter()
        .filter_map(|row| {
            row.data
                .data()
                .runtime_site
                .as_ref()
                .map(|site| (&row.id, site))
        })
        .collect();
    assert_eq!(sites.len(), 2, "{sites:?}");
    let (first_id, first) = sites.first().unwrap();
    let (second_id, second) = sites.last().unwrap();
    assert_ne!(first_id, second_id);
    assert_eq!(first.witness, second.witness);
    assert!(first.ambiguous && second.ambiguous);
    let mut encoder = ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, live.reply()).unwrap();
    let saved = archkeel_store::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert!(!saved.linked());
    assert_eq!(saved.reply().facts.coverage.scope_states, Some(states));
    for (id, site) in sites {
        let row = saved
            .reply()
            .facts
            .coverage
            .gaps
            .iter()
            .find(|row| &row.id == id)
            .unwrap();
        assert_eq!(row.data.data().runtime_site.as_ref(), Some(site));
    }
}

#[test]
fn complete_collection_can_have_no_windows() {
    use archkeel_facts::envelope::CollectionState;

    let tree = Tree::new(&[("src/app/__init__.py", "def run():\n    return 0\n")]);
    let live = crate::run::collect(Profile::Python, request(&tree).as_bytes()).unwrap();
    let facts = &live.reply().facts;
    assert_eq!(
        facts.coverage.scope_states.unwrap().windows,
        CollectionState::Complete
    );
    assert!(facts
        .coverage
        .gaps
        .iter()
        .all(|row| row.data.data().runtime_site.is_none()));
}

#[test]
fn a_planted_digest_or_a_changed_file_refuses_the_reply() {
    let tree = project();
    let root = root(&tree);
    let original = reply(&tree);

    let mut fake = original.clone();
    fake.facts.inputs[0].digest = "0".repeat(64);
    assert!(bound(&root, &fake)
        .unwrap_err()
        .contains("differs from its digest"));

    let mut fake = original.clone();
    fake.facts.source.source_digest = "0".repeat(64);
    assert!(bound(&root, &fake).unwrap_err().contains("source digest"));

    let mut fake = original.clone();
    fake.facts.inputs.pop();
    assert!(bound(&root, &fake).unwrap_err().contains("source digest"));

    fs::write(tree.root.join("src/app/service.py"), "VALUE = 2\n").unwrap();
    assert!(bound(&root, &original)
        .unwrap_err()
        .contains("differs from its digest"));
    fs::remove_file(tree.root.join("src/app/service.py")).unwrap();
    assert!(bound(&root, &original)
        .unwrap_err()
        .contains("cannot be read again"));
}

/// The refusal of a changed copy of a real survey by the store or the check of the collector
/// (AD-688), or an empty text.
fn refusal(reply: Reply) -> String {
    archkeel_store::ingest_typed(reply)
        .and_then(|ingested| crate::check(&ingested.reply().facts))
        .err()
        .unwrap_or_default()
}

#[test]
fn the_store_accepts_a_complete_survey_and_refuses_each_planted_claim() {
    use archkeel_facts::envelope::{LimitSupport, Target};
    use archkeel_facts::ids::PackageName;

    let tree = project();
    let original = reply(&tree);
    assert!(
        original.facts.coverage.full_scope,
        "{:?}",
        original.facts.coverage
    );
    assert_eq!(refusal(original.clone()), "");
    let limits = original.facts.profile_limits.unwrap();
    // AD-504: the linked survey states its symbols and its routes with the feature that binds them.
    assert_eq!(limits.dependency_symbols, LimitSupport::Supported);
    assert_eq!(limits.interface_boundary, LimitSupport::Supported);
    assert!(original
        .facts
        .capabilities
        .resolution_features
        .contains(&"import-routes-v1".to_owned()));

    type Change = fn(&mut Reply);
    let cases: [(&str, Change); 9] = [
        // AD-688: the validation table of the survey registers its sets; a block cannot widen
        // the features that the store checks.
        ("not registered", |r| {
            r.facts.validation.registered.pop();
        }),
        (
            "the store does not check the resolution feature eval-v1",
            |r| {
                let set = &mut r.facts.validation.registered[0];
                set.optional_features.push("eval-v1".to_owned());
            },
        ),
        ("not registered", |r| {
            r.facts
                .capabilities
                .resolution_features
                .push("static-imports".to_owned());
        }),
        ("profile symbol statement does not match", |r| {
            r.facts.capabilities.resolution_features.clear();
        }),
        ("profile symbol statement does not match", |r| {
            if let Some(limits) = r.facts.profile_limits.as_mut() {
                limits.dependency_symbols = LimitSupport::Unsupported;
            }
        }),
        ("external target", |r| {
            let local = r
                .facts
                .imports
                .iter_mut()
                .find(|t| matches!(t, Target::Local { .. }));
            if let Some(target) = local {
                *target = Target::External {
                    import_id: target.import_id().clone(),
                    package: PackageName::new("app"),
                };
            }
        }),
        ("a builtin target must be standard", |r| {
            let found = r
                .facts
                .imports
                .iter_mut()
                .find(|t| matches!(t, Target::External { .. }));
            if let Some(target) = found {
                *target = Target::Builtin {
                    import_id: target.import_id().clone(),
                    name: "requests".to_owned(),
                };
            }
        }),
        ("an external target must be a package", |r| {
            let found = r
                .facts
                .imports
                .iter_mut()
                .find(|t| matches!(t, Target::Builtin { .. }));
            if let Some(target) = found {
                *target = Target::External {
                    import_id: target.import_id().clone(),
                    package: PackageName::new("os"),
                };
            }
        }),
        ("a Python import has no specifier", |r| {
            if let Some(archkeel_facts::Section::Imports(records)) = r.facts.sections.first_mut() {
                if let archkeel_facts::ImportFact::Import(data) = &mut records[0].data {
                    data.type_only = Some(false);
                }
            }
        }),
    ];
    for (reason, change) in cases {
        let mut changed = original.clone();
        change(&mut changed);
        let refused = refusal(changed);
        assert!(refused.contains(reason), "{reason}: {refused}");
    }
    registered_sets(&original);
}

/// The registered sets of the validation table of the survey (AD-688; AD-450, AD-518, AD-520,
/// AD-658, AD-666, AD-680, AD-682, AD-684, AD-686): the five survey sections without a construct,
/// or with the `constructs` section and `assert` `supported`, followed by the later construct kinds
/// in their order, each `supported` or `partial`; `getattr` comes with `typing_signals`.
fn registered_sets(original: &Reply) {
    use archkeel_facts::envelope::{ConstructSupport, SectionName};
    let caps = |change: &dyn Fn(&mut Reply)| {
        let mut changed = original.clone();
        change(&mut changed);
        refusal(changed)
    };
    let drop_section = |reply: &mut Reply, name: SectionName| {
        reply
            .facts
            .capabilities
            .sections
            .retain(|each| *each != name);
        reply
            .facts
            .sections
            .retain(|each| each.name() != name.as_str());
    };
    let not_registered = "source sections or resolution features are not registered";
    let constructs = &original.facts.capabilities.constructs;
    assert_eq!(constructs.len(), 16, "{constructs:?}");
    // `getattr` without `typing_signals`, and the five first kinds with it, are no set.
    assert_eq!(
        caps(&|r| drop_section(r, SectionName::TypingSignals)),
        not_registered
    );
    let renamed = |index: usize, name: &'static str| {
        move |r: &mut Reply| r.facts.capabilities.constructs[index].name = name.to_owned()
    };
    assert_eq!(caps(&renamed(3, "not_a_construct")), not_registered);
    assert_eq!(caps(&renamed(5, "another_unknown")), not_registered);
    assert_eq!(
        caps(&|r| r.facts.capabilities.constructs[6].status = ConstructSupport::Supported),
        not_registered
    );
    assert_eq!(
        caps(&|r| r.facts.capabilities.constructs[0].status = ConstructSupport::Partial),
        not_registered
    );
    assert_eq!(
        caps(&|r| r.facts.capabilities.constructs[1].status = ConstructSupport::Decided),
        not_registered
    );
    assert_eq!(
        caps(&|r| r.facts.capabilities.sections.push(SectionName::Bindings)),
        "source sections disagree with declared capabilities"
    );
    // The routes feature is optional, and an interface statement holds exactly with it.
    let unsupported = |r: &mut Reply| {
        if let Some(limits) = r.facts.profile_limits.as_mut() {
            limits.interface_boundary = archkeel_facts::envelope::LimitSupport::Unsupported;
        }
    };
    assert_eq!(
        caps(&unsupported),
        "an interface statement holds exactly with the feature import-routes-v1"
    );
}

#[test]
fn a_survey_with_a_gap_is_incomplete_and_its_gaps_must_be_its_unknowns() {
    use archkeel_facts::Section;

    let tree = project();
    fs::write(
        tree.root.join("src/app/client.py"),
        "import importlib\nimportlib.import_module(name)\n",
    )
    .unwrap();
    let original = reply(&tree);
    assert!(!original.facts.coverage.full_scope);
    assert_eq!(refusal(original.clone()), "");

    let mut partial = original.clone();
    for section in &mut partial.facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(records[0].clone());
            records[1].id = archkeel_facts::ids::FactId::new("UNKNOWN-planted");
        }
    }
    assert!(!refusal(partial).is_empty());

    let mut hidden = original.clone();
    hidden.facts.coverage.gaps.clear();
    hidden.facts.coverage.full_scope = true;
    assert!(!refusal(hidden).is_empty());
}
