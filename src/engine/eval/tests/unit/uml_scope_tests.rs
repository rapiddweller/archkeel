// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::json;

use super::{compare, UmlOutcome};

#[test]
fn a_closed_uml_scope_keeps_extra_modules_beside_missing_rust_import_coverage() -> Result<(), String>
{
    let contract = crate::tests::contract(|raw| {
        raw[0].1["rules"] = json!([]);
        raw[0].1["declarations"] = json!({"uml": {
            "schema_version": "1.1.0", "relationships": [],
            "entities": [{"id": "scope-domain", "kind": "package", "qualified_name": "shop.src.domain",
                "language": "rust", "presence": "referenced", "provenance": ["target.md"],
                "responsibilities": ["Own these declarations."]}],
            "scopes": [{"scope_id": "scope-domain", "mode": "closed", "entity_kinds": ["module"],
                "relationship_kinds": ["imports"], "rationale": "List the domain modules.",
                "provenance": ["target.md"]}]
        }});
    }).ok_or("UML contract refused")?;
    let target = contract
        .declarations()
        .as_ref()
        .and_then(|d| d.uml().as_ref())
        .ok_or("UML target missing")?;
    let reply = crate::tests::reply_or_refusal(crate::gap_scope_tests::dropping)?;
    let model = crate::tests::derive_model(
        &contract,
        &reply,
        crate::gap_scope_tests::dropping_settings(),
    )
    .map_err(|why| why.to_string())?;
    let scope = crate::proof::Scope::of(&model);
    let (outcome, holds, _) = compare(&model, target, None, &scope);
    assert!(
        holds.iter().any(|reason| reason
            .to_string()
            .contains("missing Rust written site coverage")),
        "{holds:?}"
    );
    let UmlOutcome::Fail(violations) = outcome else {
        return Err("unlisted modules must fail the target".to_owned());
    };
    assert!(violations
        .iter()
        .any(|diff| diff.cause == "closed scope holds an unlisted module"
            && diff.fact == crate::gap_scope_tests::ORDER));
    Ok(())
}

fn module_fn_rec(
    module_name: &str,
    id: &str,
    name: &str,
) -> archkeel_facts::Record<archkeel_facts::SymbolFact> {
    use archkeel_facts::data::{CallableData, Declared};
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
    use archkeel_facts::nested::VisibilityDetail;
    use archkeel_facts::vocab::{Area, EvidenceClass};
    use archkeel_facts::{Record, SymbolFact};

    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: format!("{module_name}.{name}"),
        subjects: vec![format!("{module_name}.{name}")],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-m")],
        fact_ids: Vec::new(),
        data: SymbolFact::Function(CallableData::declared(
            Declared {
                module: ModuleName::new(module_name),
                package: PackageName::new("app"),
                name: name.to_owned(),
                qualified_name: format!("{module_name}.{name}"),
                parent: Some(module_name.to_owned()),
                lexical_parent_id: None,
                unique: true,
                visibility: VisibilityDetail {
                    basis: "declared".to_owned(),
                    kind: "public".to_owned(),
                    spelling: "def".to_owned(),
                },
            },
            None,
        )),
    }
}

fn closed_scope_contract(
    package_scope: bool,
    module_name: &str,
) -> Result<archkeel_contract::Contract, String> {
    use archkeel_contract::testing::{node, tree};

    let (scope_id, scope_entity) = if package_scope {
        (
            "pkg",
            json!({"id": "pkg", "kind": "package", "qualified_name": "app",
                   "language": "python", "presence": "referenced", "provenance": ["target.md"],
                   "responsibilities": ["Own app modules."]}),
        )
    } else {
        (
            "m",
            json!({"id": "m", "kind": "module", "qualified_name": module_name,
                   "language": "python", "presence": "planned", "provenance": ["target.md"],
                   "responsibilities": ["Own local functions."], "file_path": "app/m.py"}),
        )
    };
    let mut entities = vec![scope_entity];
    if package_scope {
        entities.push(
            json!({"id": "m", "kind": "module", "qualified_name": module_name,
            "language": "python", "presence": "planned", "provenance": ["target.md"],
            "responsibilities": ["Own local functions."], "file_path": "app/m.py"}),
        );
    }
    entities.push(
        json!({"id": "f", "kind": "function", "qualified_name": format!("{module_name}.f"),
        "language": "python", "presence": "planned", "provenance": ["target.md"],
        "responsibilities": ["Reference g."], "parent_id": "m"}),
    );
    entities.push(
        json!({"id": "g", "kind": "function", "qualified_name": format!("{module_name}.g"),
        "language": "python", "presence": "planned", "provenance": ["target.md"],
        "responsibilities": ["Target of f."], "parent_id": "m"}),
    );

    let mut root = node("sys");
    root["rules"] = json!([]);
    root["declarations"] = json!({"uml": {
        "schema_version": "1.1.0",
        "entities": entities,
        "relationships": [
            {"id": "r-fg", "kind": "references", "source_id": "f", "target_id": "g",
             "provenance": ["target.md"], "reason": "f references g."}
        ],
        "scopes": [
            {"scope_id": scope_id, "mode": "closed", "entity_kinds": [],
             "relationship_kinds": ["references"], "rationale": "List all references.",
             "provenance": ["target.md"]}
        ]
    }});
    tree(&[("", root)])
        .map(|built| built.comparison().clone())
        .map_err(|why| why.to_string())
}

fn closed_scope_uml_outcome(
    package_scope: bool,
    sites: &[(
        &str,
        &str,
        &str,
        archkeel_facts::nullable::Nullable<archkeel_facts::ids::FactId>,
        &str,
    )],
) -> Result<(UmlOutcome, Vec<archkeel_model::Reason>), String> {
    use archkeel_facts::data::ReferenceData;
    use archkeel_facts::envelope::Profile;
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
    use archkeel_facts::sections::Section;
    use archkeel_facts::vocab::{Area, EvidenceClass, Status, Use as VocabUse};
    use archkeel_facts::{Record, ReferenceFact};
    use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};

    let module_name = "app.m";
    let contract = closed_scope_contract(package_scope, module_name)?;
    let target = contract
        .declarations()
        .as_ref()
        .and_then(|d| d.uml().as_ref())
        .ok_or("UML target missing")?;

    let mut observed = crate::evidence_scope_tests::base_reply(
        Profile::Python,
        "app",
        &[
            ("FILE-m", "app/m.py", module_name, "app"),
            ("FILE-a", "app/a.py", "app.a", "app"),
        ],
    );
    let symbols = observed
        .facts
        .sections
        .iter_mut()
        .find_map(|s| match s {
            Section::Symbols(list) => Some(list),
            _ => None,
        })
        .ok_or("symbols section missing")?;
    symbols.push(module_fn_rec(module_name, "SYM-f", "f"));
    symbols.push(module_fn_rec(module_name, "SYM-g", "g"));
    symbols.push(module_fn_rec(module_name, "SYM-h", "h"));

    let refs = observed
        .facts
        .sections
        .iter_mut()
        .find_map(|s| match s {
            Section::References(list) => Some(list),
            _ => None,
        })
        .ok_or("references section missing")?;
    for (id, source_module, source_name, source_definition_id, target_name) in sites {
        let evidence_id = if *source_module == "app.a" {
            "EVD-FILE-a"
        } else {
            "EVD-FILE-m"
        };
        let mut ref_data = ReferenceData::new(
            format!("{target_name}()"),
            (ModuleName::new(*source_module), (*source_name).to_owned()),
            (Status::Resolved, VocabUse::Value),
            vec![format!("{module_name}.{target_name}")],
        );
        ref_data.source_definition_id = source_definition_id.clone();
        refs.push(Record {
            id: FactId::new(*id),
            evidence_class: EvidenceClass::Fact,
            area: Area::CallHierarchy,
            title: format!("{source_name} -> {module_name}.{target_name}"),
            subjects: vec![(*source_name).to_owned()],
            evidence_ids: vec![EvidenceId::new(evidence_id)],
            fact_ids: Vec::new(),
            data: ReferenceFact::Reference(ref_data),
        });
    }

    let reply = archkeel_admission::ingest_typed(observed)?;
    let settings = Settings::new(
        "app".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["app".to_owned()])
    .with_producer(Producer::Trusted);
    let needs = Needs::from_reasons([Need::UmlTarget]);
    let graph = Graph::derive_for(&reply, settings, &needs, TrojanHorses::default())
        .map_err(|why| why.to_string())?;
    let model = Model::of_directories(&contract, graph, None).map_err(|why| why.1.to_string())?;
    let scope = crate::proof::Scope::of(&model);
    let (outcome, holds, _) = compare(&model, target, None, &scope);
    Ok((outcome, holds))
}

fn outcome_label(outcome: &UmlOutcome) -> &'static str {
    match outcome {
        UmlOutcome::Pass => "PASS",
        UmlOutcome::Fail(_) => "FAIL",
        UmlOutcome::Unknown(_) => "UNKNOWN",
    }
}

#[test]
fn closed_module_scope_skips_refscope_and_stays_unknown() -> Result<(), String> {
    use archkeel_facts::nullable::Nullable;
    for target_name in ["g", "h"] {
        let (outcome, _) = closed_scope_uml_outcome(
            false,
            &[("REF-1", "app.m", "app.m.f", Nullable::Null, target_name)],
        )?;
        let UmlOutcome::Unknown(archkeel_model::UmlGap::Undecided { count, kinds, .. }) = outcome
        else {
            return Err(format!(
                "module scope must keep refscope target={target_name} as UNKNOWN, got: {}",
                outcome_label(&outcome)
            ));
        };
        assert_eq!(count, 2, "target={target_name} kinds={kinds:?}");
        assert_eq!(
            kinds,
            vec![
                "closed scope completeness: the facts state no complete module inventory"
                    .to_owned(),
                "references inventory is not complete".to_owned(),
            ],
            "target={target_name}"
        );
    }
    Ok(())
}

#[test]
fn package_scope_fails_unlisted_refscope_target_with_evidence() -> Result<(), String> {
    use archkeel_facts::nullable::Nullable;
    let (outcome, _) =
        closed_scope_uml_outcome(true, &[("REF-1", "app.m", "app.m.f", Nullable::Null, "h")])?;
    let UmlOutcome::Fail(diffs) = outcome else {
        return Err(format!(
            "package scope must FAIL unlisted refscope target h, got: {}",
            outcome_label(&outcome)
        ));
    };
    let found = diffs
        .iter()
        .find(|diff| diff.cause == "closed scope holds an unlisted relationship")
        .ok_or_else(|| format!("missing unlisted FAIL diff: {diffs:?}"))?;
    assert!(
        found.evidence.iter().any(|id| id == "EVD-FILE-m"),
        "expected EVD-FILE-m evidence, got: {found:?}"
    );
    Ok(())
}

#[test]
fn package_scope_fails_cross_module_refscope_targeting_listed_symbol() -> Result<(), String> {
    use archkeel_facts::nullable::Nullable;
    let (outcome, _) =
        closed_scope_uml_outcome(true, &[("REF-1", "app.a", "app.a", Nullable::Null, "g")])?;
    let UmlOutcome::Fail(diffs) = outcome else {
        return Err(format!(
            "package scope must FAIL cross-module refscope app.a -> app.m.g, got: {}",
            outcome_label(&outcome)
        ));
    };
    let found = diffs
        .iter()
        .find(|diff| diff.cause == "closed scope holds an unlisted relationship")
        .ok_or_else(|| format!("missing unlisted FAIL diff: {diffs:?}"))?;
    assert!(
        found.evidence.iter().any(|id| id == "EVD-FILE-a"),
        "expected EVD-FILE-a evidence, got: {found:?}"
    );
    Ok(())
}

#[test]
fn closed_module_scope_accepts_listed_reference_with_identified_source() -> Result<(), String> {
    use archkeel_facts::ids::FactId;
    use archkeel_facts::nullable::Nullable;
    let (outcome, _) = closed_scope_uml_outcome(
        false,
        &[(
            "REF-1",
            "app.m",
            "app.m.f",
            Nullable::Value(FactId::new("SYM-f")),
            "g",
        )],
    )?;
    let UmlOutcome::Unknown(archkeel_model::UmlGap::Undecided { count, kinds, .. }) = outcome
    else {
        return Err(format!(
            "listed reference without complete inventory must be UNKNOWN, got: {}",
            outcome_label(&outcome)
        ));
    };
    assert_eq!(count, 1, "{kinds:?}");
    assert_eq!(
        kinds,
        vec!["closed scope completeness: the facts state no complete module inventory".to_owned()]
    );
    Ok(())
}

#[test]
fn closed_module_scope_fails_unlisted_reference_with_identified_source() -> Result<(), String> {
    use archkeel_facts::ids::FactId;
    use archkeel_facts::nullable::Nullable;
    let (outcome, _) = closed_scope_uml_outcome(
        false,
        &[(
            "REF-1",
            "app.m",
            "app.m.f",
            Nullable::Value(FactId::new("SYM-f")),
            "h",
        )],
    )?;
    let UmlOutcome::Fail(diffs) = outcome else {
        return Err(format!(
            "unlisted reference with identified source must FAIL, got: {}",
            outcome_label(&outcome)
        ));
    };
    assert!(
        diffs
            .iter()
            .any(|diff| diff.cause == "closed scope holds an unlisted relationship"),
        "expected unlisted relationship FAIL, got: {diffs:?}"
    );
    Ok(())
}

#[test]
fn closed_module_scope_keeps_fail_over_unknown_for_mixed_sites() -> Result<(), String> {
    use archkeel_facts::ids::FactId;
    use archkeel_facts::nullable::Nullable;
    let (outcome, holds) = closed_scope_uml_outcome(
        false,
        &[
            ("REF-missing", "app.m", "app.m.f", Nullable::Null, "g"),
            (
                "REF-extra",
                "app.m",
                "app.m.f",
                Nullable::Value(FactId::new("SYM-f")),
                "h",
            ),
        ],
    )?;
    let UmlOutcome::Fail(diffs) = outcome else {
        return Err(format!(
            "FAIL must outrank UNKNOWN in mixed scope, got: {}",
            outcome_label(&outcome)
        ));
    };
    assert!(
        diffs
            .iter()
            .any(|diff| diff.cause == "closed scope holds an unlisted relationship"),
        "{diffs:?}"
    );
    assert!(
        holds.iter().any(|r| r
            .to_string()
            .contains("references inventory is not complete")),
        "references inventory hold must be preserved alongside FAIL: {holds:?}"
    );
    Ok(())
}

#[test]
fn package_prefix_scope_keeps_unlisted_ref_placeholder_as_fail() -> Result<(), String> {
    use archkeel_facts::nullable::Nullable;
    let (outcome, _) = closed_scope_uml_outcome(
        true,
        &[(
            "REF-ext",
            "app.m",
            "app.m.unknown_caller",
            Nullable::Absent,
            "h",
        )],
    )?;
    let UmlOutcome::Fail(diffs) = outcome else {
        return Err(format!(
            "package prefix scope must keep ref: placeholder unlisted site as FAIL, got: {}",
            outcome_label(&outcome)
        ));
    };
    assert!(
        diffs
            .iter()
            .any(|diff| diff.cause == "closed scope holds an unlisted relationship"),
        "{diffs:?}"
    );
    Ok(())
}
