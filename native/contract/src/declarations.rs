// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `declarations` object of the contract.

use crate::error::{invalid, Parsed};
use crate::json::{field, has, Json, Object};
use crate::model::{ComponentLabel, ItemId, Package};
use crate::model_declarations::{
    BudgetName, Compat, CouplingBudget, Declarations, FacadeBudget, MeasurementBudget,
};
use crate::model_uml::{GraphSchemaVersion, Target};
use crate::names::dotted_name;
use crate::premises::DeclaredPremise;
use crate::read::{
    count, fields, listed_strings, nonempty_field, present, repeats, strings_field, text,
};
use crate::trojan_horse_reach::TrojanHorseReach;
use crate::uml::target;
use crate::version::{ContractVersion, Feature};
use crate::words::value_of;

const KEYS: [&str; 14] = [
    "public_api",
    "public_api_provenance",
    "context_roots",
    "context_roots_provenance",
    "compat",
    "measurement_budgets",
    "facade_budgets",
    "coupling_budgets",
    "uml",
    "trojan_horse_reach",
    "door_reach",
    "premises",
    "window_patterns",
    "window_approvals",
];

/// The declarations object with only its known keys.
pub(crate) fn declarations_object(raw: &Json) -> Parsed<&Object> {
    let object = crate::read::object(raw, "contract.declarations")?;
    if field(object, "window_approvals").is_some() {
        return Err(invalid(
            "window_approvals are retired; use reviewed window_patterns with typed witnesses",
        ));
    }
    fields(raw, &[], &KEYS, "contract.declarations")
}

/// `records(key)`: an absent key is empty, any value but an array is an error.
fn records<'a>(object: &'a Object, key: &str) -> Parsed<&'a [Json]> {
    match field(object, key) {
        None => Ok(&[]),
        Some(Json::Array(items)) => Ok(items),
        Some(_) => Err(invalid(format!(
            "contract.declarations.{key} must be an array"
        ))),
    }
}

fn each<T>(object: &Object, key: &str, parse: impl Fn(&Json, &str) -> Parsed<T>) -> Parsed<Vec<T>> {
    records(object, key)?
        .iter()
        .enumerate()
        .map(|(index, raw)| parse(raw, &format!("{key}[{index}]")))
        .collect()
}

/// The records of step 2.
pub(crate) struct Records {
    compat: Vec<Compat>,
    measurement_budgets: Vec<MeasurementBudget>,
    facade_budgets: Option<Vec<FacadeBudget>>,
    coupling_budgets: Option<Vec<CouplingBudget>>,
    pub(crate) uml: Option<Target>,
    trojan_horse_reach: Vec<TrojanHorseReach>,
    deprecated: bool,
    premises: Vec<DeclaredPremise>,
    window_patterns: Vec<crate::window_patterns::WindowPattern>,
}

/// The ids of step 2 that the contract ID check counts.
pub(crate) fn record_ids(records: &Records) -> Vec<&ItemId> {
    let trojan_horses = records.trojan_horse_reach.iter().map(|item| &item.id);
    let premises = records.premises.iter().map(|item| &item.id);
    trojan_horses
        .chain(premises)
        .chain(
            records
                .window_patterns
                .iter()
                .flat_map(|pattern| [&pattern.id, &pattern.premise_id]),
        )
        .collect()
}

/// The budgets of step 2, for the interface budget check.
pub(crate) fn budgets(records: &Records) -> (&[FacadeBudget], &[CouplingBudget]) {
    (
        records.facade_budgets.as_deref().unwrap_or_default(),
        records.coupling_budgets.as_deref().unwrap_or_default(),
    )
}

fn optional_records<T>(
    object: &Object,
    key: &str,
    parse: impl Fn(&Json, &str) -> Parsed<T>,
) -> Parsed<Option<Vec<T>>> {
    if has(object, key) {
        each(object, key, parse).map(Some)
    } else {
        Ok(None)
    }
}

/// The records after the components.
pub(crate) fn later_records(object: &Object, version: ContractVersion) -> Parsed<Records> {
    let compat = each(object, "compat", compat)?;
    let modules_of_compat: Vec<&Package> = compat.iter().map(|item| &item.module).collect();
    if repeats(&modules_of_compat) {
        return Err(invalid(
            "contract.declarations.compat modules must be unique",
        ));
    }
    let measurement_budgets = each(object, "measurement_budgets", measurement_budget)?;
    let names: Vec<BudgetName> = measurement_budgets.iter().map(|item| item.name).collect();
    if repeats(&names) {
        return Err(invalid(
            "contract.declarations.measurement_budgets repeats a name",
        ));
    }
    let facade_budgets = optional_records(object, "facade_budgets", facade_budget)?;
    let coupling_budgets = optional_records(object, "coupling_budgets", coupling_budget)?;
    let uml = uml(object, version)?;
    let premises = crate::premises::premises(object, version)?;
    let (trojan_horse_reach, deprecated) =
        crate::trojan_horse_reach::trojan_horse_reach(object, version)?;
    let window_patterns = each(object, "window_patterns", |raw, label| {
        crate::window_patterns::read(raw, label, version)
    })?;
    let mut site_keys = std::collections::BTreeSet::new();
    for pattern in &window_patterns {
        for member in &pattern.members {
            if matches!(
                &member.witness,
                crate::window_patterns::PatternWitness::Runtime(_)
            ) && !site_keys.insert((
                pattern.window_kind,
                &member.path,
                &member.caller,
                &member.witness,
            )) {
                return Err(invalid("window_patterns repeat a runtime site key"));
            }
        }
    }
    let user_code = trojan_horse_reach.iter().any(|item| item.user_code);
    if user_code
        && !premises
            .iter()
            .any(|item| item.name == crate::premises::PremiseName::UserCodeOutsideProduct)
    {
        return Err(invalid(
            "a trojan_horse_reach record with user_code requires the premise user_code_outside_product in contract.declarations.premises",
        ));
    }
    Ok(Records {
        compat,
        measurement_budgets,
        facade_budgets,
        coupling_budgets,
        uml,
        trojan_horse_reach,
        deprecated,
        premises,
        window_patterns,
    })
}

fn uml(object: &Object, version: ContractVersion) -> Parsed<Option<Target>> {
    let Some(raw) = field(object, "uml") else {
        return Ok(None);
    };
    if !crate::version::supports(version, Feature::Uml) {
        return Err(invalid(
            "UML declarations require contract schema_version 2.2.0",
        ));
    }
    let parsed = target(raw)?;
    let planned = crate::version::supports(version, Feature::PlannedComponentOwner);
    if parsed.schema_version == GraphSchemaVersion::V1_3 && !planned {
        return Err(invalid(
            "UML schema_version 1.3.0 requires contract schema_version 2.4.0",
        ));
    }
    Ok(Some(parsed))
}

/// The string lists and the whole declarations.
pub(crate) fn finish(object: &Object, records: Records) -> Parsed<Declarations> {
    let label = "contract.declarations";
    Ok(Declarations {
        public_api: listed_strings(object, "public_api", label)?,
        public_api_provenance: listed_strings(object, "public_api_provenance", label)?,
        context_roots: listed_strings(object, "context_roots", label)?,
        context_roots_provenance: listed_strings(object, "context_roots_provenance", label)?,
        compat: records.compat,
        measurement_budgets: records.measurement_budgets,
        facade_budgets: records.facade_budgets,
        coupling_budgets: records.coupling_budgets,
        uml: records.uml,
        trojan_horse_reach: records.trojan_horse_reach,
        deprecated_spelling: records.deprecated,
        premises: records.premises,
        window_patterns: records.window_patterns,
    })
}

pub(crate) const COMPAT_FIELDS: [&str; 3] = ["module", "target", "lifetime"];

fn compat(raw: &Json, label: &str) -> Parsed<Compat> {
    let item = fields(raw, &COMPAT_FIELDS, &[], label)?;
    let module = text(present(item, "module", label)?, &format!("{label}.module"))?;
    let target = text(present(item, "target", label)?, &format!("{label}.target"))?;
    if !dotted_name(module) || !dotted_name(target) {
        return Err(invalid(format!(
            "{label}.module and target must be dotted module names"
        )));
    }
    if module == target {
        return Err(invalid(format!("{label}.module and target must differ")));
    }
    let lifetime = match present(item, "lifetime", label)? {
        Json::Text(word) => value_of(word),
        _ => None,
    }
    .ok_or_else(|| invalid(format!("{label}.lifetime must be permanent or migration")))?;
    Ok(Compat {
        module: Package(module.to_owned()),
        target: Package(target.to_owned()),
        lifetime,
    })
}

fn measurement_budget(raw: &Json, label: &str) -> Parsed<MeasurementBudget> {
    let item = fields(raw, &["name", "provenance"], &[], label)?;
    let name_text = text(present(item, "name", label)?, &format!("{label}.name"))?;
    let name = value_of(name_text).ok_or_else(|| {
        invalid(format!(
            "{label}.name is not a supported measurement budget"
        ))
    })?;
    Ok(MeasurementBudget {
        name,
        provenance: strings_field(item, "provenance", label, true)?,
    })
}

fn facade_budget(raw: &Json, label: &str) -> Parsed<FacadeBudget> {
    let item = fields(raw, &["component", "max_names", "provenance"], &[], label)?;
    Ok(FacadeBudget {
        component: nonempty_field(item, "component", label)?,
        max_names: count(
            present(item, "max_names", label)?,
            &format!("{label}.max_names"),
        )?,
        provenance: strings_field(item, "provenance", label, true)?,
    })
}

fn coupling_budget(raw: &Json, label: &str) -> Parsed<CouplingBudget> {
    let item = fields(
        raw,
        &["source", "target", "max_names", "provenance"],
        &[],
        label,
    )?;
    Ok(CouplingBudget {
        source: nonempty_field::<ComponentLabel>(item, "source", label)?,
        target: nonempty_field(item, "target", label)?,
        max_names: count(
            present(item, "max_names", label)?,
            &format!("{label}.max_names"),
        )?,
        provenance: strings_field(item, "provenance", label, true)?,
    })
}
