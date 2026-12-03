// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::{Component, ParsedContract};
use archkeel_facts::data::GapData;
use archkeel_facts::envelope::{Coverage, FileFact};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::GapFact;
use archkeel_facts::Record;

use crate::coverage::{incomplete, Incomplete};
use crate::ids::sealed::Sealed;
use crate::ids::{ComponentId, Id, ModuleId, Table};
use crate::modules::Module;
use crate::ownership::{in_scope, owner_of, source_modules};
use crate::reason::{Input, Reason, Unsupported};
use crate::section::{Porting, Section, Slice};
use crate::verdict::{Decision, Verdict};

#[test]
fn each_contract_reads_the_same_load_with_its_own_premise() -> Result<(), &'static str> {
    use std::sync::Arc;

    use archkeel_facts::identity::outside_script_id;
    use archkeel_facts::page_load::{PageLoad, PageLoadTarget, PageWrite};

    use crate::graph::Graph;
    use crate::model::Model;
    use crate::page_boundary::STATIC_SERVING;
    use crate::proof::State;
    use crate::settings::{Producer, Settings};

    let mut facts = crate::edges::tests::golden().unwrap().facts;
    facts.adapter.name = facts.profile.as_str().to_owned();
    facts.page_loads = Some(vec![PageLoad {
        page: "src/index.html".to_owned(),
        source: "src/index.html".to_owned(),
        line: 1,
        url: Some("../boot.js".to_owned()),
        target: PageLoadTarget::File {
            path: "boot.js".to_owned(),
            outside_write: Some(PageWrite {
                id: outside_script_id("boot.js"),
                line: 2,
                global_names: Some(vec!["Math".to_owned()]),
            }),
        },
    }]);
    let graph = Arc::new(
        Graph::recorded(
            &facts,
            Settings::default()
                .with_producer(Producer::Trusted)
                .with_door_rules(true),
        )
        .unwrap(),
    );
    let mut contract = serde_json::json!({
        "schema_version": "3.26.0", "components": [], "rules": []
    });
    let read = |value: &serde_json::Value| {
        let text = serde_json::to_vec(value).unwrap();
        let ParsedContract::Complete(parsed) = archkeel_contract::parse(&text).unwrap() else {
            return Err("expected a complete contract");
        };
        let components = Model::components_of(&parsed).unwrap();
        Ok(Model::made(
            parsed,
            components,
            Arc::clone(&graph),
            (State::Complete, State::Complete),
            None,
        ))
    };
    let without = read(&contract)?;
    assert!(without.window_findings().is_empty());
    assert_eq!(without.page_load_gaps().len(), 1);
    contract["declarations"] = serde_json::json!({
        "premises": [{
            "id": "P-PAGES", "name": archkeel_contract::premise_word(STATIC_SERVING),
            "rationale": "Serve the page from its directory.", "provenance": ["README.md"]
        }]
    });
    let with = read(&contract)?;
    assert!(with.page_load_gaps().is_empty());
    assert_eq!(
        with.window(&outside_script_id("boot.js")).unwrap().line,
        Some(2)
    );
    assert!(graph.windows().is_empty());
    Ok(())
}

impl crate::graph::Graph {
    /// Recorded inputs for unit tests only; no production caller can bypass the store.
    pub(crate) fn recorded(
        facts: &archkeel_facts::envelope::Facts,
        settings: crate::settings::Settings,
    ) -> Result<Self, Reason> {
        Self::from_facts(
            facts,
            facts.analysis_capabilities(),
            settings,
            &crate::Needs::default(),
        )
    }
}

#[test]
fn each_section_has_a_unique_name_that_names_it_back() {
    let names: Vec<&str> = Section::ALL.iter().map(|s| s.name()).collect();
    let unique: std::collections::BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(unique.len(), names.len(), "{names:?}");
    for section in Section::ALL {
        assert_eq!(Section::of_name(section.name()), Some(*section));
    }
    assert_eq!(Section::of_name("transitive_paths"), None);
}

#[test]
fn slice_s3_owns_the_four_topology_sections() {
    let s3: Vec<Section> = Section::ALL
        .iter()
        .copied()
        .filter(|section| section.porting() == Porting::Slice(Slice::S3))
        .collect();
    assert_eq!(
        s3,
        vec![
            Section::Packages,
            Section::Modules,
            Section::DependencyEdges,
            Section::Cycles
        ]
    );
}

#[test]
fn an_unported_section_names_the_slice_that_ports_it() {
    let reason = Reason::Unsupported(Unsupported::Section(Section::Metrics));
    assert_eq!(
        reason.to_string(),
        "unsupported: section metrics: slice S10 ports it"
    );
    let store = Reason::Unsupported(Unsupported::Section(Section::Evidence));
    assert!(store.to_string().contains("the store writes it"));
    // Slice S4 makes the scope proof and no section; each section that it does not write names
    // what its rows need (AD-378).
    let paths = Reason::Unsupported(Unsupported::Section(Section::PathObservations));
    assert_eq!(
        paths.to_string(),
        "unsupported: section path_observations: no slice owns it yet; it holds the declared \
         paths of the contract over the package edges"
    );
}

#[test]
fn an_unknown_carries_its_reason_and_no_pass_exists_without_the_proof() {
    let reason = Reason::Unsupported(Unsupported::ScopeProof(crate::causes::Part::ForeignRule));
    let decision = Decision::unknown(reason.clone());
    assert_eq!(decision.verdict(), &Verdict::Unknown);
    assert_eq!(decision.reason(), Some(&reason));
    assert_eq!(Decision::fail().reason(), None);
    assert_eq!(Decision::fail().verdict(), &Verdict::Fail);
    assert!(matches!(
        Decision::passed("R".to_owned(), 0).verdict(),
        Verdict::Pass(_)
    ));
}

#[test]
fn a_missing_input_has_its_own_reason() {
    let reason = Reason::MissingInput(Input::Reply);
    assert_eq!(
        reason.to_string(),
        "missing input: no valid collector reply"
    );
    assert!(!reason.to_string().contains("slice"));
}

#[test]
fn a_table_gives_ids_in_order_and_an_id_reads_its_row() {
    let table = Table::<ComponentId, &str>::of_rows(vec!["a", "b"]);
    assert!(table.is_some());
    let Some(table) = table else { return };
    let ids: Vec<usize> = table.iter().map(|(id, _)| id.index()).collect();
    assert_eq!(ids, vec![0, 1]);
    assert_eq!(table.get(ComponentId::from_index(1)), Some(&"b"));
    assert_eq!(table.get(ComponentId::from_index(2)), None);
    assert_eq!(ModuleId::from_index(1).index(), 1);
}

#[test]
fn a_contract_with_mounts_names_what_the_core_does_not_decide() {
    let reason = Reason::Unsupported(Unsupported::InsideTree);
    assert_eq!(
        reason.to_string(),
        "unsupported: the contract mounts inside contracts that the shell has not sent"
    );
    let rule = Reason::Unsupported(Unsupported::InsideRule).to_string();
    assert!(rule.contains("a rule of an inside contract"), "{rule}");
    let scope = Reason::Unsupported(Unsupported::TreeScope).to_string();
    assert!(
        scope.contains("the scope proof of a contract tree"),
        "{scope}"
    );
}

#[test]
fn a_scope_matches_whole_segments_only() {
    assert!(in_scope("shop.src", "shop.src"));
    assert!(in_scope("shop.src.data", "shop.src"));
    assert!(!in_scope("shop.srcx", "shop.src"));
    assert!(!in_scope("shop", "shop.src"));
}

fn file(module: &str, package: &str, path: &str) -> FileFact {
    FileFact {
        id: FactId::new(format!("MOD-{module}")),
        rel_path: path.to_owned(),
        module: ModuleName::new(module),
        package: PackageName::new(package),
        all_exports: Vec::new(),
        all_literal: false,
        compatibility_logic_free: false,
        stable_bindings: Vec::new(),
        literal_tuples: Default::default(),
        loader_calls: Default::default(),
        blank: false,
        class_inventory_empty: None,
        class_inventory_site: None,
        evidence_id: EvidenceId::new(format!("EVD-{path}")),
    }
}

#[test]
fn modules_keep_the_reply_order_and_packages_sort_by_name() {
    let files = [
        file("b.z", "b", "b/z.ts"),
        file("a.y", "a", "a/y.ts"),
        file("b.x", "b", "b/x.ts"),
    ];
    let Ok((modules, packages)) = crate::modules::tables(&files) else {
        fail("three files make a model");
        return;
    };
    let names: Vec<&str> = modules.iter().map(|(_, module)| module.name()).collect();
    assert_eq!(names, ["b.z", "a.y", "b.x"]);
    let packages: Vec<(&str, Vec<usize>)> = packages
        .iter()
        .map(|(_, p)| (p.name(), p.modules().iter().map(|m| m.index()).collect()))
        .collect();
    assert_eq!(packages, [("a", vec![1]), ("b", vec![0, 2])]);
    let first = modules.get(ModuleId::from_index(0));
    // `stable_id("MOD", "b.z")` of `ir/facts.py`.
    assert_eq!(first.map(Module::fact_id), Some("MOD-d55b1134d40767ff"));
}

#[test]
fn a_module_keeps_its_exports_sorted_by_code_point_and_its_two_flags() {
    let mut exported = file("a.y", "a", "a/y.ts");
    exported.all_exports = vec![
        "b".to_owned(),
        "B".to_owned(),
        "\u{e9}".to_owned(),
        "a".to_owned(),
    ];
    exported.all_literal = true;
    exported.compatibility_logic_free = true;
    let (modules, packages) = crate::modules::tables(&[exported]).unwrap();
    let module = modules.get(ModuleId::from_index(0)).unwrap();
    assert_eq!(module.exports(), ["B", "a", "b", "\u{e9}"]);
    assert!(module.exports_literal() && module.compatibility_logic_free());
    // `stable_id("PKG", "a")` of `ir/facts.py`.
    let package = packages.iter().next().map(|(_, p)| p.fact_id().to_owned());
    assert_eq!(package.as_deref(), Some("PKG-ca978112ca1bbdca"));
}

fn components(json: &str) -> Option<Table<ComponentId, Component>> {
    let text = format!(r#"{{"schema_version": "2.2.0", "components": {json}, "rules": []}}"#);
    let parsed = archkeel_contract::parse(text.as_bytes());
    let Ok(ParsedContract::Complete(contract)) = parsed else {
        fail(&format!("the contract parses: {parsed:?}"));
        return None;
    };
    Table::of_rows(contract.components().to_vec())
}

fn component(id: &str, packages: &str, exact: &str) -> String {
    format!(
        r#"{{"id": "{id}", "label": "{id}", "packages": {packages},
        "responsibilities": ["Own it."], "forbidden_responsibilities": [], "provenance": ["docs/a.md"],
        "exact_modules": {exact}}}"#
    )
}

#[test]
fn a_module_has_an_owner_only_when_exactly_one_component_claims_it() {
    let Some(table) = components(&format!(
        "[{}, {}, {}]",
        component("COMP-A", r#"["shop"]"#, "[]"),
        component("COMP-B", r#"["shop.inner"]"#, r#"["other.one"]"#),
        component("COMP-C", r#"["other"]"#, "[]"),
    )) else {
        fail("three components make a table");
        return;
    };
    let id = |index| Some(ComponentId::from_index(index));
    assert_eq!(owner_of(&table, "shop.outer"), id(0));
    // A nested package of two components and a module named by two components own nothing.
    assert_eq!(owner_of(&table, "shop.inner.x"), None);
    assert_eq!(owner_of(&table, "other.one"), None);
    assert_eq!(owner_of(&table, "other.two"), id(2));
    assert_eq!(owner_of(&table, "elsewhere"), None);
}

#[test]
fn a_source_that_names_a_component_package_selects_all_its_modules() {
    let Some(table) = components(&format!(
        "[{}]",
        component("COMP-A", r#"["shop.a", "shop.b"]"#, "[]")
    )) else {
        fail("one component makes a table");
        return;
    };
    let files = [
        file("shop.a.x", "shop.a", "a/x.ts"),
        file("shop.b.y", "shop.b", "b/y.ts"),
    ];
    let Ok((modules, _)) = crate::modules::tables(&files) else {
        fail("two files make a model");
        return;
    };
    assert_eq!(source_modules(&table, &modules, "shop.a").len(), 2);
    assert_eq!(source_modules(&table, &modules, "shop.b.y").len(), 1);
    assert_eq!(source_modules(&table, &modules, "shop.c").len(), 0);
}

#[test]
fn a_package_of_two_components_selects_the_modules_of_the_last_one() {
    let Some(table) = components(&format!(
        "[{}, {}]",
        component("COMP-A", r#"["shop.a", "shop.x"]"#, "[]"),
        component("COMP-B", r#"["shop.a", "shop.y"]"#, "[]"),
    )) else {
        fail("two components make a table");
        return;
    };
    let files = [
        file("shop.a.m", "shop.a", "a/m.ts"),
        file("shop.x.m", "shop.x", "x/m.ts"),
        file("shop.y.m", "shop.y", "y/m.ts"),
    ];
    let Ok((modules, _)) = crate::modules::tables(&files) else {
        fail("three files make a model");
        return;
    };
    let selected: Vec<usize> = source_modules(&table, &modules, "shop.a")
        .into_iter()
        .map(|id| id.index())
        .collect();
    assert_eq!(selected, [0, 2]);
}

fn coverage(selected: &[&str], gaps: Vec<Record<GapFact>>) -> Coverage {
    Coverage {
        measures: None,
        files_parsed: 1,
        files_read: 1,
        full_scope: gaps.is_empty(),
        gaps,
        selected_files: selected.iter().map(|path| (*path).to_owned()).collect(),
    }
}

fn gap(source_module: Option<&str>) -> Record<GapFact> {
    let mut data = GapData::at("unreadable", "shop.a");
    data.source_module = source_module.map(ModuleName::new);
    Record::unknown(
        FactId::new("UNKNOWN-1"),
        "unreadable",
        None,
        "shop.a",
        GapFact::CollectionGap(data),
    )
}

#[test]
fn the_reply_proves_an_incomplete_scope_only_with_a_gap_that_no_contract_drops() {
    let found = |coverage: &Coverage| {
        let classes = crate::gap_class::classes(coverage, |_| true);
        let whole = classes
            .iter()
            .filter(|class| **class == crate::gap_class::Class::Whole)
            .count();
        incomplete(coverage, whole, 0)
    };
    assert_eq!(found(&coverage(&["a.ts"], Vec::new())), None);
    assert_eq!(
        found(&coverage(&[], Vec::new())),
        Some(Incomplete::NoSourceFiles)
    );
    let certain = coverage(&["a.ts"], vec![gap(None), gap(Some("shop.a"))]);
    assert_eq!(
        found(&certain),
        Some(Incomplete::CoverageGaps {
            whole: 2,
            reported: 2
        })
    );
    // A gap between two modules can be allowed by the contract (`drop_allowed_pair_gaps`).
    assert_eq!(found(&coverage(&["a.ts"], vec![gap(Some("shop.b"))])), None);
}

/// Fail the test with a message (clippy refuses `panic!` in this workspace).
fn fail(message: &str) {
    assert_eq!(message, "", "the test setup failed");
}
