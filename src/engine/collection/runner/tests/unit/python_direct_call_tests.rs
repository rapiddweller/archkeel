// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Direct-call witness and bounded-scope controls.

use super::*;

#[test]
fn direct_calls_need_the_live_links_to_the_caller_and_provider() {
    use archkeel_facts::envelope::Target;

    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        (
            "src/app/service.py",
            "def sink():\n    return 1\ndef other():\n    return 2\n",
        ),
        (
            "src/app/client.py",
            "from app.service import sink\nfrom app.service import other\n\ndef run():\n    return sink()\n",
        ),
    ]);
    let original = reply(&tree);
    let witnesses = original.facts.direct_calls.as_ref().unwrap();
    assert_eq!(witnesses.len(), 1);
    assert!(archkeel_admission::ingest_typed(original.clone()).is_ok());

    let mut forged = original.clone();
    forged.facts.direct_calls.as_mut().unwrap()[0].2 = None;
    assert_eq!(
        archkeel_admission::ingest_typed(forged).err().as_deref(),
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
        archkeel_admission::ingest_typed(unresolved)
            .err()
            .as_deref(),
        Some("invalid direct-call witness")
    );

    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &original).unwrap();
    let saved = archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20).unwrap();
    assert!(!saved.linked());
    assert_eq!(saved.facts().direct_calls.as_ref(), Some(witnesses));

    let mut archived = serde_json::to_value(&original).unwrap();
    archived["facts"]["direct_calls"][0][1] = json!("SYM-forged");
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &archived).unwrap();
    assert_eq!(
        archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20)
            .err()
            .as_deref(),
        Some("invalid direct-call witness")
    );
    let other = original
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            archkeel_facts::Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .find(|row| row.title == "other")
        .unwrap()
        .id
        .clone();
    let mut forged = original.clone();
    forged.facts.direct_calls.as_mut().unwrap()[0].1 = other;
    assert_eq!(
        archkeel_admission::ingest_typed(forged.clone())
            .err()
            .as_deref(),
        Some("invalid direct-call witness")
    );
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &forged).unwrap();
    assert_eq!(
        archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 20)
            .err()
            .as_deref(),
        Some("invalid direct-call witness")
    );
}
/// The paths of the windows in the coverage gaps. The shop is not whole-scan complete before the
/// planted hazard: `OrderRepository` is named in other modules, so its `self._root = root` is not
/// proven own state (AD-2260 rules 6 and 10) and stays a window at its site. The direct call does not
/// depend on that coverage, and the planted hazard adds one window and keeps the other.
fn window_paths(facts: &archkeel_facts::envelope::Facts) -> Vec<String> {
    let mut found: Vec<_> = (facts.coverage.gaps.iter())
        .filter_map(|gap| {
            gap.payload()
                .data()
                .runtime_site
                .as_ref()
                .map(|site| site.path.clone())
        })
        .collect();
    found.sort();
    found
}

/// A reply that is stored and read again keeps its partial scope and the direct call.
fn assert_saved_keeps_call(
    partial_reply: &crate::Scanned,
    baseline: &archkeel_facts::envelope::DirectCall,
) {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, partial_reply.reply.reply()).unwrap();
    let saved = archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 22).unwrap();
    assert!(!saved.facts().coverage.full_scope);
    assert!(saved
        .facts()
        .direct_calls
        .as_ref()
        .unwrap()
        .contains(baseline));
}

fn find_read_option_site(clean: &archkeel_facts::envelope::Facts) -> String {
    use archkeel_facts::{sections::Section, CallFact};
    // Locate the written `read_option` call by its expression, target, and evidence rather than a
    // pinned SITE hash, since #3299 keys SITE ids on (module.rel, span, title).
    clean
        .sections
        .iter()
        .find_map(|section| {
            let Section::Calls(rows) = section else {
                return None;
            };
            rows.iter().find_map(|row| {
                matches!(row.payload(), CallFact::Calls(call)
                    if call.expression == "read_option"
                        && call.targets == ["shop.app.catalog.read_option"]
                        && row.evidence_ids.iter().any(|id| id.as_str() == "EVD-72b6050eb4f2c075"))
                .then(|| row.fact_id().as_str().to_owned())
            })
        })
        .unwrap()
}

#[test]
fn a_shop_direct_call_needs_its_binding_and_not_whole_scan_coverage() {
    use archkeel_facts::{envelope::CollectionState, CallFact, Section};

    #[cfg(unix)]
    super::navigation::stage_helper();
    let root = crate::tests::repository("F-architecture");
    let scan = || {
        let identity = crate::Identity {
            config: "shop/archkeel.toml",
            ..crate::tests::identity(root.to_str().unwrap())
        };
        let clock = None;
        let directories = crate::ContractFiles::directory(&identity, 1 << 26, None).unwrap();
        LanguagePrepared::prepare(&identity, &directories, Some(1 << 26), clock, true)
            .unwrap()
            .collect(clock, true)
            .unwrap()
    };
    let clean = scan();
    let clean = clean.reply.facts();
    assert_eq!(window_paths(clean), ["shop/store/repository.py"]);
    assert_eq!(
        clean.coverage.scope_states.unwrap().source_calls,
        CollectionState::Complete
    );
    let site = find_read_option_site(clean);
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
    let partial = partial_reply.reply.facts();
    assert!(!partial.coverage.full_scope);
    let states = partial.coverage.scope_states.unwrap();
    assert_eq!(states.source, CollectionState::Partial);
    assert_eq!(states.source_calls, CollectionState::Complete);
    assert!(partial.coverage.gaps.iter().any(|gap| {
        gap.payload()
            .data()
            .runtime_site
            .as_ref()
            .is_some_and(|site| site.path == "shop/model/entities.py")
    }));
    assert_eq!(
        window_paths(partial),
        ["shop/model/entities.py", "shop/store/repository.py"],
    );
    assert!(partial.direct_calls.as_ref().unwrap().contains(baseline));
    assert_saved_keeps_call(&partial_reply, baseline);
    assert!(partial.sections.iter().any(|section| {
        matches!(section, Section::Calls(rows) if rows.iter().any(|row| {
            row.fact_id().as_str() == site && matches!(row.payload(), CallFact::Calls(call) if call.expression == "read_option"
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
    let opaque = opaque.reply.facts();
    let call = opaque.sections.iter().find_map(|section| {
        let Section::Calls(rows) = section else { return None };
        rows.iter().find(|row| matches!(row.payload(), CallFact::Calls(call) if
            call.expression == "read_option" && call.source_scope == "shop.app.orders.read_catalog_option"
            && call.targets.is_empty()))
    }).unwrap();
    assert!(!call.evidence_ids.is_empty());
    assert!(opaque
        .direct_calls
        .as_ref()
        .unwrap()
        .iter()
        .all(|(id, _, _)| id != call.fact_id()));

    fs::write(root.join("shop/model/broken.py"), "def broken(\n").unwrap();
    let text = fs::read_to_string(&orders).unwrap();
    fs::write(&orders, format!(
        "{text}\n\nclass Worker:\n    def run(self):\n        return 1\n\n    def start(self):\n        return self.run()\n",
    )).unwrap();
    let unread = scan();
    let unread = unread.reply.facts();
    assert_eq!(
        unread.coverage.scope_states.unwrap().source_calls,
        CollectionState::Partial,
    );
    assert!(unread.source_call_candidates.iter().any(|call| {
        call.expression == "self.run" && call.target == "shop.app.orders.Worker.run"
    }));
}
