// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_facade_requires_one_public_declaration_in_every_build() {
    use archkeel_facts::door::Configuration;
    use archkeel_facts::ids::FactId;

    let item = Binding {
        module: "app.api".into(),
        name: "Published".into(),
        exposed: true,
        identity: "nominal".into(),
        original_identity: Some("alias".into()),
        reexport_definition: Some(Ok(FactId::new("declaration".to_owned()))),
    };
    let read = |second: Vec<Binding>, complete| {
        let sites = WrittenSites {
            complete,
            unavailable: None,
            platform_coverage: Vec::new(),
            configurations: vec![
                Configuration {
                    bindings: vec![item.clone()],
                    ..Default::default()
                },
                Configuration {
                    bindings: second,
                    ..Default::default()
                },
            ],
        };
        DoorInventory::read(&sites).publications.names["app.api:Published"]
            .as_ref()
            .ok()
            .cloned()
    };
    let alternate = Binding {
        original_identity: Some("release".into()),
        ..item.clone()
    };
    assert_eq!(
        read(vec![alternate.clone()], true),
        Some(FactId::new("declaration".to_owned()))
    );
    assert_eq!(read(vec![alternate, item.clone()], true), None);
    assert_eq!(read(vec![item.clone()], false), None);
    assert_eq!(read(vec![], true), None);
    for invalid in [
        Binding {
            exposed: false,
            ..item.clone()
        },
        Binding {
            original_identity: None,
            ..item.clone()
        },
        Binding {
            reexport_definition: None,
            ..item.clone()
        },
        Binding {
            reexport_definition: Some(Ok(FactId::new("other".to_owned()))),
            ..item.clone()
        },
    ] {
        assert_eq!(read(vec![invalid], true), None);
    }
}

#[test]
fn a_reexport_keeps_its_compiler_origin() {
    let site = Site {
        source: "app.consumer".to_owned(),
        target_kind: None,
        other_crate: true,
        evidence: "EVD-alias".to_owned(),
        identity: None,
        used: Use::Entry {
            module: "app.provider".to_owned(),
            name: Some("Lang".to_owned()),
            identity: "profile".to_owned(),
            prefix: false,
            origin: Some(("app.provider.vocab".to_owned(), "Profile".to_owned())),
        },
    };
    assert_eq!(
        imports(&site)[0].reexport_chain(),
        ["app.provider.vocab.Profile"]
    );
    let binding = |identity: &str, module: &str, exposed| Binding {
        original_identity: None,
        reexport_definition: None,
        module: module.to_owned(),
        name: "Lang".to_owned(),
        identity: identity.to_owned(),
        exposed,
    };
    let doors = DoorInventory::read(&WrittenSites {
        complete: true,
        unavailable: None,
        platform_coverage: Vec::new(),
        configurations: vec![archkeel_facts::door::Configuration {
            sites: vec![site],
            bindings: vec![
                binding("profile", "app.first", true),
                binding("another", "app.other", true),
                binding("profile", "app.private", false),
                binding("profile", "app.second", true),
            ],
            ..Default::default()
        }],
    });
    let modules: Vec<_> = doors
        .possible_reexport_names("Lang")
        .into_iter()
        .map(|(_, module)| module)
        .collect();
    assert_eq!(modules, ["app.first", "app.second"]);
    assert!(doors.possible_reexport_names("Profile").is_empty());
}

#[test]
fn unlocated_sites_with_the_same_evidence_keep_distinct_ids() {
    let site = |identity: &str| Site {
        source: "app.caller".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-module".to_owned(),
        identity: Some(identity.to_owned()),
        used: Use::Unresolved(archkeel_facts::door::UnresolvedCause::UnlocatedSpan),
    };
    let first = imports(&site("owner:1"));
    let second = imports(&site("owner:2"));
    assert_ne!(first[0].id(), second[0].id());
    assert_eq!(first[0].id(), imports(&site("owner:1"))[0].id());
}

#[test]
fn a_written_user_needs_an_unambiguous_binding_to_the_named_item() {
    let binding = |identity: &str| Binding {
        original_identity: None,
        reexport_definition: None,
        module: "app.provider".to_owned(),
        name: "read".to_owned(),
        identity: identity.to_owned(),
        exposed: true,
    };
    let mut facts = WrittenSites {
        platform_coverage: Vec::new(),
        unavailable: None,
        complete: true,
        configurations: vec![archkeel_facts::door::Configuration {
            bindings: vec![binding("function")],
            sites: vec![Site {
                source: "app.caller".to_owned(),
                target_kind: None,
                other_crate: false,
                evidence: "EVD-call".to_owned(),
                identity: None,
                used: Use::Entry {
                    module: "app.provider".to_owned(),
                    name: Some("read".to_owned()),
                    identity: "function".to_owned(),
                    prefix: false,
                    origin: None,
                },
            }],
            ..archkeel_facts::door::Configuration::default()
        }],
    };
    assert_eq!(DoorInventory::read(&facts).named_uses().len(), 1);
    facts.configurations[0].bindings.push(binding("type_alias"));
    assert_eq!(DoorInventory::read(&facts).named_uses().len(), 0);
}

#[test]
fn a_written_operation_uses_its_compiler_owner() {
    let facts = WrittenSites {
        platform_coverage: Vec::new(),
        unavailable: None,
        complete: true,
        configurations: vec![archkeel_facts::door::Configuration {
            bindings: vec![Binding {
                original_identity: None,
                reexport_definition: None,
                module: "app.provider".to_owned(),
                name: "Value".to_owned(),
                identity: "type".to_owned(),
                exposed: true,
            }],
            sites: vec![Site {
                source: "app.caller".to_owned(),
                target_kind: None,
                other_crate: false,
                evidence: "EVD-field".to_owned(),
                identity: None,
                used: Use::Operation {
                    module: Some("app.provider".to_owned()),
                    facade: Some("app.provider".to_owned()),
                    name: "Value".to_owned(),
                    owner: Some("type".to_owned()),
                    member: None,
                    field: false,
                    field_public: None,
                    callable: "field".to_owned(),
                    nominal: true,
                    implementation: None,
                },
            }],
            ..archkeel_facts::door::Configuration::default()
        }],
    };
    assert_eq!(DoorInventory::read(&facts).named_uses().len(), 1);
}

/// A body without compiler type facts leaves the rules over its module UNKNOWN (AD-2260 rule 12).
#[test]
fn a_no_typeck_row_keeps_the_receipt_of_its_module_open() -> Result<(), Box<dyn std::error::Error>>
{
    use archkeel_contract::Contract;
    use archkeel_facts::door::UnresolvedCause;
    use serde_json::json;

    use crate::{Graph, Model, Producer, Settings};

    let contract: Contract = archkeel_contract::testing::architecture_fixture_contract(&[
        json!({"id": "REQUIRES", "kind": "complete_requires"}),
    ])?;
    let mut facts = crate::edges::tests::golden().ok_or("golden reply")?.facts;
    facts.files[0].module = archkeel_facts::ids::ModuleName::new("shop.app.orders");
    facts.files[0].rel_path = "shop/app/orders.py".to_owned();
    let receipt = |sites: Vec<Site>| -> Result<bool, Box<dyn std::error::Error>> {
        let settings = Settings::new(
            "shop".to_owned(),
            Some(facts.analysis_capabilities()),
            vec![],
        )
        .with_producer(Producer::Trusted);
        let mut graph = Graph::recorded(&facts, settings).map_err(|r| r.to_string())?;
        graph.written_doors = Some(DoorInventory::read(&WrittenSites {
            platform_coverage: Vec::new(),
            unavailable: None,
            complete: true,
            configurations: vec![archkeel_facts::door::Configuration {
                sites,
                ..archkeel_facts::door::Configuration::default()
            }],
        }));
        let model = Model::of_directories(&contract, graph, None)
            .map_err(|refused| refused.1.to_string())?;
        let doors = model.graph().written_doors().ok_or("written doors")?;
        let covered = doors
            .owned_sites(&model)
            .all(|site| !matches!(site.route, crate::WrittenRoute::Unresolved(_)));
        Ok(covered)
    };
    let site = |used| Site {
        source: "shop.app.orders".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-body".to_owned(),
        identity: None,
        used,
    };
    assert!(!receipt(vec![site(Use::Unresolved(
        UnresolvedCause::NoTypeck
    ))])?);
    assert!(receipt(vec![])?);
    Ok(())
}

fn written_import_record(
    id: &str,
    src: &str,
    tgt: &str,
    symbol: Option<&str>,
    evd_id: &str,
    module_level: bool,
) -> archkeel_facts::Record<ImportFact> {
    use archkeel_facts::data::ImportData;
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
    use archkeel_facts::vocab::Area;

    let mut data = ImportData::statement();
    data.source_module = ModuleName::new(src);
    data.source_package = PackageName::new("app");
    data.target_module = ModuleName::new(tgt);
    data.target_package = PackageName::new("app");
    data.symbol = symbol.map(str::to_owned);
    data.module_level_import = module_level;
    data.written_binding = Some(true);
    archkeel_facts::Record::fact(
        FactId::new(id),
        Area::Source,
        format!("{src} -> {tgt}"),
        vec![src.to_owned(), tgt.to_owned()],
        vec![EvidenceId::new(evd_id)],
        ImportFact::Import(data),
    )
}

fn written_cfg_fixture() -> archkeel_facts::envelope::Facts {
    use archkeel_facts::door::Configuration;
    use archkeel_facts::envelope::{Evidence, FileFact, Publication, Target};
    use archkeel_facts::ids::EvidenceId;

    let mut facts = crate::edges::tests::golden().expect("golden reply").facts;
    let file = |rel: &str, module: &str, evd: &str| {
        FileFact::of(
            (rel, module),
            false,
            Some(false),
            evd.into(),
            Publication::ImportsOnly,
        )
    };
    facts.files = vec![
        file("app/cli.rs", "app.cli", "EVD-compiled"),
        file("app/plain.rs", "app.plain", "EVD-back"),
        file("app/other.rs", "app.other", "EVD-compiled"),
    ];
    let evd = |id: &str, path: &str, line: i64, text: &str| Evidence {
        id: EvidenceId::new(id),
        file: path.into(),
        line,
        end_line: line,
        column: 1,
        excerpt: text.into(),
    };
    facts.evidence = vec![
        evd("EVD-compiled", "app/cli.rs", 1, "use crate::other::h;"),
        evd("EVD-cfg-use", "app/cli.rs", 3, "use crate::plain::g;"),
        evd("EVD-cfg-call", "app/cli.rs", 5, "crate::plain::g()"),
        evd("EVD-back", "app/plain.rs", 1, "use crate::cli::f;"),
    ];
    facts.sections = vec![Section::Imports(vec![
        written_import_record(
            "IMP-compiled",
            "app.cli",
            "app.other",
            Some("h"),
            "EVD-compiled",
            true,
        ),
        written_import_record(
            "IMP-cfg-use",
            "app.cli",
            "app.plain",
            Some("g"),
            "EVD-cfg-use",
            true,
        ),
        written_import_record(
            "IMP-cfg-call",
            "app.cli",
            "app.plain",
            Some("g"),
            "EVD-cfg-call",
            false,
        ),
    ])];
    facts.imports = vec![
        Target::local("IMP-compiled", "app.other", "app/other.rs"),
        Target::local("IMP-cfg-use", "app.plain", "app/plain.rs"),
        Target::local("IMP-cfg-call", "app.plain", "app/plain.rs"),
    ];
    let site = |src: &str, tgt: &str, evd_id: &str| Site {
        source: src.into(),
        target_kind: None,
        other_crate: false,
        evidence: evd_id.into(),
        identity: None,
        used: Use::Entry {
            module: tgt.into(),
            name: Some("h".into()),
            identity: format!("{tgt}:h"),
            prefix: false,
            origin: None,
        },
    };
    let sites = vec![
        site("app.cli", "app.other", "EVD-compiled"),
        site("app.plain", "app.cli", "EVD-back"),
    ];
    facts.written_sites = Some(WrittenSites {
        complete: true,
        unavailable: None,
        platform_coverage: Vec::new(),
        configurations: vec![
            Configuration {
                name: "check".into(),
                sites: sites.clone(),
                ..Default::default()
            },
            Configuration {
                name: "release".into(),
                sites,
                ..Default::default()
            },
        ],
    });
    facts
}

/// Uncovered module-level written imports stay once alongside compiler sites, without duplicating
/// compiled lines or adding non-module-level syntax paths (AD-2406, #3263).
#[test]
fn compiler_facts_preserve_uncovered_module_level_written_imports_once() {
    use crate::{Graph, Producer, Settings};

    let facts = written_cfg_fixture();
    let mut analysis = facts.analysis_capabilities();
    analysis.written_sites_required = true;
    let settings =
        Settings::new("app".into(), Some(analysis), vec![]).with_producer(Producer::Trusted);
    let graph = Graph::from_facts(&facts, analysis, settings, Default::default(), true)
        .expect("graph derived");

    // `IMP-compiled` was already covered by compiler sites (not duplicated), `IMP-cfg-call` is
    // not module-level (skipped), and `IMP-cfg-use` is preserved exactly once across configs.
    let written_ids: Vec<_> = graph
        .imports()
        .iter()
        .filter(|import| import.written_binding() == Some(true))
        .map(Import::id)
        .collect();
    assert_eq!(written_ids, ["IMP-cfg-use"]);

    // Cross-slice cycle (`app.plain -> app.cli` in compiler configs + `app.cli -> app.plain` in
    // preserved written imports) is detected without duplicating `IMP-cfg-use`.
    assert!(graph
        .cycles()
        .iter()
        .any(|cycle| cycle.members() == ["app.cli", "app.plain"]));
}

fn same_line_compiled_sites() -> WrittenSites {
    use archkeel_facts::door::Configuration;

    let entry = |tgt: &str, name: &str, evd_id: &str, origin: Option<(&str, &str)>| Site {
        source: "app.cli".into(),
        target_kind: None,
        other_crate: false,
        evidence: evd_id.into(),
        identity: None,
        used: Use::Entry {
            module: tgt.into(),
            name: Some(name.into()),
            identity: format!("{tgt}:{name}"),
            prefix: false,
            origin: origin.map(|(m, n)| (m.to_owned(), n.to_owned())),
        },
    };
    WrittenSites {
        complete: true,
        unavailable: None,
        platform_coverage: Vec::new(),
        configurations: vec![Configuration {
            name: "check".into(),
            sites: vec![
                entry("app.other", "h", "EVD-l1-other", None),
                entry("app.plain", "a", "EVD-l2-plain-a", None),
                Site {
                    source: "app.cli".into(),
                    target_kind: None,
                    other_crate: true,
                    evidence: "EVD-l3-serde".into(),
                    identity: None,
                    used: Use::External {
                        krate: "serde".into(),
                        identity: "serde::Serialize".into(),
                        macro_path: None,
                    },
                },
                entry("app.facade", "g", "EVD-l4-facade", Some(("app.plain", "g"))),
                entry("app.plain", "a", "EVD-multi-span", None),
            ],
            ..Default::default()
        }],
    }
}

fn same_line_dedup_fixture() -> archkeel_facts::envelope::Facts {
    use archkeel_facts::envelope::{Evidence, FileFact, Publication, Target};
    use archkeel_facts::ids::{EvidenceId, PackageName};

    let mut facts = written_cfg_fixture();
    facts.files.push(FileFact::of(
        ("app/facade.rs", "app.facade"),
        false,
        Some(false),
        "EVD-compiled".into(),
        Publication::ImportsOnly,
    ));
    let evd = |id: &str, line: i64, end_line: i64| Evidence {
        id: EvidenceId::new(id),
        file: "app/cli.rs".into(),
        line,
        end_line,
        column: 1,
        excerpt: String::new(),
    };
    facts.evidence = vec![
        evd("EVD-l1-other", 1, 1),
        evd("EVD-l1-plain-g", 1, 1),
        evd("EVD-l2-plain-a", 2, 2),
        evd("EVD-l2-plain-b", 2, 2),
        evd("EVD-l3-serde", 3, 3),
        evd("EVD-l3-winapi", 3, 3),
        evd("EVD-l4-facade", 4, 4),
        evd("EVD-l4-plain-k", 4, 4),
        evd("EVD-multi-span", 6, 9),
        evd("EVD-multi-a", 7, 7),
        evd("EVD-multi-b", 8, 8),
    ];
    let rows = [
        ("IMP-l1-other", "app.other", Some("h"), "EVD-l1-other"),
        ("IMP-l1-plain-g", "app.plain", Some("g"), "EVD-l1-plain-g"),
        ("IMP-l2-plain-a", "app.plain", Some("a"), "EVD-l2-plain-a"),
        ("IMP-l2-plain-b", "app.plain", Some("b"), "EVD-l2-plain-b"),
        ("IMP-l3-serde", "serde", None, "EVD-l3-serde"),
        ("IMP-l3-winapi", "winapi", None, "EVD-l3-winapi"),
        ("IMP-l4-facade", "app.facade", Some("g"), "EVD-l4-facade"),
        (
            "IMP-l4-plain-origin",
            "app.plain",
            Some("g"),
            "EVD-l4-facade",
        ),
        ("IMP-l4-plain-k", "app.plain", Some("k"), "EVD-l4-plain-k"),
        ("IMP-multi-a", "app.plain", Some("a"), "EVD-multi-a"),
        ("IMP-multi-b", "app.plain", Some("b"), "EVD-multi-b"),
    ];
    facts.sections = vec![Section::Imports(
        rows.iter()
            .map(|&(id, tgt, sym, evd_id)| {
                written_import_record(id, "app.cli", tgt, sym, evd_id, true)
            })
            .collect(),
    )];
    facts.imports = rows
        .iter()
        .map(|&(id, tgt, _, _)| match tgt {
            "serde" | "winapi" => Target::External {
                import_id: archkeel_facts::ids::FactId::new(id),
                package: PackageName::new(tgt),
            },
            _ => Target::local(id, tgt, &format!("{}.rs", tgt.replace('.', "/"))),
        })
        .collect();
    facts.written_sites = Some(same_line_compiled_sites());
    facts
}

/// Same-line compiled imports must not drop uncovered `use` imports of another module, another
/// symbol of the same module, or another external crate; compiled re-exports still cover their
/// resolved origin target without leaking a bypass edge (#3263).
#[test]
fn same_line_dedup_keys_by_target_and_symbol_and_covers_reexport_origin() {
    use crate::{Graph, Producer, Settings};

    let facts = same_line_dedup_fixture();
    let mut analysis = facts.analysis_capabilities();
    analysis.written_sites_required = true;
    let settings =
        Settings::new("app".into(), Some(analysis), vec![]).with_producer(Producer::Trusted);
    let graph = Graph::from_facts(&facts, analysis, settings, Default::default(), true)
        .expect("graph derived");
    let kept: Vec<_> = graph
        .imports()
        .iter()
        .filter(|import| import.written_binding() == Some(true))
        .map(Import::id)
        .collect();
    assert_eq!(
        kept,
        [
            "IMP-l1-plain-g",
            "IMP-l2-plain-b",
            "IMP-l3-winapi",
            "IMP-l4-plain-k",
            "IMP-multi-b",
        ]
    );
}

fn reexport_without_origin_rows() -> [(
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
); 12] {
    [
        // 1. Compiled module re-export (`pub use crate::plain as p;`, `use crate::facade::p;`).
        ("IMP-mod-facade", "app.facade", Some("p"), Some("EVD-mod")),
        ("IMP-mod-plain", "app.plain", None, Some("EVD-mod")),
        // 2. Compiled external-crate re-export (`pub use serde::Serialize;`).
        (
            "IMP-ext-facade",
            "app.facade",
            Some("Serialize"),
            Some("EVD-ext"),
        ),
        ("IMP-ext-serde", "serde", None, Some("EVD-ext")),
        // 3. Compiled glob over a re-exported module (`use crate::facade::p::*;`).
        ("IMP-glob-facade", "app.facade", Some("p"), Some("EVD-glob")),
        ("IMP-glob-plain", "app.plain", Some("*"), Some("EVD-glob")),
        // 4. Same line: compiled `use crate::facade::g;` + uncompiled `#[cfg(windows)] use crate::plain::g;`.
        (
            "IMP-same-facade",
            "app.facade",
            Some("g"),
            Some("EVD-same-facade"),
        ),
        (
            "IMP-same-resolved",
            "app.plain",
            Some("g"),
            Some("EVD-same-facade"),
        ),
        (
            "IMP-same-cfg-plain",
            "app.plain",
            Some("g"),
            Some("EVD-same-cfg-plain"),
        ),
        // 5. Uncompiled `#[cfg(windows)] use crate::facade::g;` control retains both hops.
        (
            "IMP-cfg-facade",
            "app.facade",
            Some("g"),
            Some("EVD-cfg-facade"),
        ),
        (
            "IMP-cfg-plain",
            "app.plain",
            Some("g"),
            Some("EVD-cfg-facade"),
        ),
        // 6. Evidence-less written import is unaffected.
        ("IMP-no-evd", "app.other", Some("h"), None),
    ]
}

fn reexport_without_origin_fixture() -> archkeel_facts::envelope::Facts {
    use archkeel_facts::door::Configuration;
    use archkeel_facts::envelope::{Evidence, FileFact, Publication, Target};
    use archkeel_facts::ids::{EvidenceId, PackageName};

    let mut facts = written_cfg_fixture();
    facts.files.push(FileFact::of(
        ("app/facade.rs", "app.facade"),
        false,
        Some(false),
        "EVD-mod".into(),
        Publication::ImportsOnly,
    ));
    let evd = |id: &str, line: i64, column: i64| Evidence {
        id: EvidenceId::new(id),
        file: "app/cli.rs".into(),
        line,
        end_line: line,
        column,
        excerpt: String::new(),
    };
    facts.evidence = vec![
        evd("EVD-mod", 1, 20),
        evd("EVD-ext", 2, 20),
        evd("EVD-glob", 3, 22),
        evd("EVD-same-facade", 4, 20),
        evd("EVD-same-cfg-plain", 4, 55),
        evd("EVD-cfg-facade", 6, 20),
    ];
    let rows = reexport_without_origin_rows();
    facts.sections = vec![Section::Imports(
        rows.iter()
            .map(|&(id, tgt, sym, evd_id)| {
                let mut record = written_import_record(
                    id,
                    "app.cli",
                    tgt,
                    sym,
                    evd_id.unwrap_or("EVD-mod"),
                    true,
                );
                if evd_id.is_none() {
                    record.evidence_ids.clear();
                }
                record
            })
            .collect(),
    )];
    facts.imports = rows
        .iter()
        .map(|&(id, tgt, _, _)| match tgt {
            "serde" => Target::External {
                import_id: archkeel_facts::ids::FactId::new(id),
                package: PackageName::new(tgt),
            },
            _ => Target::local(id, tgt, &format!("{}.rs", tgt.replace('.', "/"))),
        })
        .collect();
    let entry = |name: &str, evd_id: &str, origin: Option<(&str, &str)>| Site {
        source: "app.cli".into(),
        target_kind: None,
        other_crate: false,
        evidence: evd_id.into(),
        identity: None,
        used: Use::Entry {
            module: "app.facade".into(),
            name: Some(name.into()),
            identity: format!("app.facade:{name}"),
            prefix: false,
            origin: origin.map(|(m, n)| (m.to_owned(), n.to_owned())),
        },
    };
    facts.written_sites = Some(WrittenSites {
        complete: true,
        unavailable: None,
        platform_coverage: Vec::new(),
        configurations: vec![Configuration {
            name: "check".into(),
            sites: vec![
                entry("p", "EVD-mod", None),
                entry("Serialize", "EVD-ext", None),
                entry("p", "EVD-glob", None),
                entry("g", "EVD-same-facade", Some(("app.plain", "g"))),
            ],
            ..Default::default()
        }],
    });
    facts
}

/// Compiled re-exports without `Use::Entry.origin` (module re-exports, external-crate re-exports,
/// and globs over re-exported modules) share `(source_module, evidence_id)` between the syntax
/// facade hop and its resolved target; covering the facade hop must drop the bypass target without
/// dropping uncompiled `#[cfg]` facade imports, distinct same-line imports, or evidence-less rows
/// (#3263).
#[test]
fn compiled_reexports_without_origin_do_not_leak_resolved_bypass_targets() {
    use crate::{Graph, Producer, Settings};

    let facts = reexport_without_origin_fixture();
    let mut analysis = facts.analysis_capabilities();
    analysis.written_sites_required = true;
    let settings =
        Settings::new("app".into(), Some(analysis), vec![]).with_producer(Producer::Trusted);
    let graph = Graph::from_facts(&facts, analysis, settings, Default::default(), true)
        .expect("graph derived");
    let kept: Vec<_> = graph
        .imports()
        .iter()
        .filter(|import| import.written_binding() == Some(true))
        .map(Import::id)
        .collect();
    assert_eq!(
        kept,
        [
            "IMP-same-cfg-plain",
            "IMP-cfg-facade",
            "IMP-cfg-plain",
            "IMP-no-evd",
        ]
    );
}

/// `cycles_of_components` and `shortest_import_chains` both read the preserved written tail slice
/// alongside each compiler configuration without duplicating imports or shifting indices (#3263).
#[test]
fn component_cycles_and_shortest_chains_include_preserved_written_tail() {
    use std::collections::BTreeSet;

    use archkeel_contract::testing::{node, tree};
    use serde_json::json;

    use crate::{
        cycles_of_components, shortest_import_chains, Graph, Model, ModuleSelection, Producer,
        Settings,
    };

    let mut facts = written_cfg_fixture();
    facts.files[0].rel_path = "cli/mod.rs".into();
    facts.files[1].rel_path = "plain/mod.rs".into();
    facts.files[2].rel_path = "other/mod.rs".into();
    let mut analysis = facts.analysis_capabilities();
    analysis.written_sites_required = true;
    let settings =
        Settings::new("app".into(), Some(analysis), vec![]).with_producer(Producer::Trusted);
    let graph = Graph::from_facts(&facts, analysis, settings, Default::default(), true)
        .expect("graph derived");

    let mut root = node("root");
    root["owns"] = json!([]);
    let mut cli = node("cli");
    cli["owns"] = json!(["cli/mod.rs"]);
    let mut plain = node("plain");
    plain["owns"] = json!(["plain/mod.rs"]);
    let mut other = node("other");
    other["owns"] = json!(["other/mod.rs"]);
    let contract = tree(&[("", root), ("cli", cli), ("plain", plain), ("other", other)])
        .expect("contract parsed");
    let model = Model::of_directories(contract.comparison(), graph, None).expect("model built");

    // `app.plain -> app.cli` (compiler) + `app.cli -> app.plain` (preserved tail) closes a cycle
    // and resolves exact import indices in `graph.imports()`.
    let cycles = cycles_of_components(&model);
    assert_eq!(cycles.len(), 1);
    assert_eq!(cycles[0].members(), ["cli", "plain"]);
    let cycle_ids: Vec<_> = cycles[0].imports(&model).iter().map(|i| i.id()).collect();
    assert!(cycle_ids.contains(&"IMP-cfg-use"));
    assert_eq!(cycle_ids.len(), 2);

    // `app.plain -> app.cli` (compiler) -> `app.cli -> app.other` (compiler) and
    // `app.plain -> app.cli` (compiler) -> `app.cli -> app.plain` (preserved tail) -> check chain
    // ending at `IMP-cfg-use`: `app.plain -> app.cli -> app.plain` has length 2 from `app.plain`
    // when ending at `app.cli -> app.plain`, or `app.other`? Here `app.plain -> app.cli` +
    // `app.cli -> app.other` checks compiler hop, and `ends = {IMP-cfg-use}` checks tail hop!
    let ends: BTreeSet<&str> = BTreeSet::from(["IMP-cfg-use"]);
    let chains = shortest_import_chains(
        model.graph(),
        ModuleSelection::Prefix("app.plain"),
        &ends,
        true,
    );
    let chain = chains.get("app.plain").expect("chain through tail import");
    assert_eq!(chain.len(), 2);
    assert_eq!(chain[0].source_module(), "app.plain");
    assert_eq!(chain[0].target_module(), "app.cli");
    assert_eq!(chain[1].id(), "IMP-cfg-use");
}
