// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `Rules` request: call eval for the rule and run decisions, then present the results.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{head_of, Contract, RuleKind};
use archkeel_eval::{Outcome, RunRows};
use archkeel_facts::reason::GapKind;
use archkeel_model::{ModelTree, Reason, UmlGap, UmlTarget, Unsupported};
use archkeel_report::{Named, Ruling};

use crate::contract::Usable;

/// What an inside-contract tree adds to the root rules: the scoped id and kind of each rule of
/// its mounts, and the number of mounts. Each contract of the tree has its own model (AD-385);
/// a PASS needs the scope proof of the model whose contract holds the rule.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    inside: Vec<(String, RuleKind)>,
    mounts: usize,
}

impl Tree {
    /// A tree of the given inside rules and number of mounts (a test builds the second line).
    #[cfg(test)]
    pub(crate) fn new(inside: Vec<(String, RuleKind)>, mounts: usize) -> Tree {
        Tree { inside, mounts }
    }

    pub(crate) fn of(usable: &Usable) -> Tree {
        Tree {
            inside: usable.inside.clone(),
            mounts: usable.tree.as_ref().map_or(0, |tree| tree.mounts().len()),
        }
    }
}

/// The outcome of each rule of each contract of the tree, or none when the run has no model
/// (the sections read them).
pub(crate) fn outcomes(models: Result<&ModelTree, Reason>) -> Vec<Outcome> {
    match models {
        Ok(models) => archkeel_eval::evaluate_tree(models),
        Err(_) => Vec::new(),
    }
}

pub(crate) fn ruling(
    models: Result<&ModelTree, &Reason>,
    mut named: Named,
    keep_links: bool,
) -> Result<(Ruling, BTreeMap<String, BTreeSet<String>>), String> {
    let subject = models.ok().filter(|_| named.contract.is_none());
    let rules: Vec<_> = subject
        .into_iter()
        .flat_map(ModelTree::models)
        .map(|model| (model, archkeel_eval::evaluate(model, named.hold.as_ref())))
        .collect();
    let uml = named.uml.take().map(|(id, target)| {
        let result = subject
            .map(|tree| archkeel_eval::decide_uml(tree, &target))
            .ok_or_else(|| models.err().cloned().unwrap_or_else(|| uml_gap(target)));
        (id, result)
    });
    let builtins = named.fixed_runtime_load.as_ref().map(|rule| {
        let hold = named.contract.as_deref();
        (
            archkeel_eval::windows_accepted(models, rule, hold),
            archkeel_eval::fixed_runtime_load(models, rule, hold),
        )
    });
    if subject.is_some()
        && rules.iter().all(|(_, outcomes)| outcomes.is_empty())
        && uml.is_none()
        && named.rules.is_empty()
    {
        named.contract = Some(Reason::Unsupported(Unsupported::NoRules).to_string());
        named.contract_kind = Some(GapKind::NoDecidedRule);
    }
    let evaluated = archkeel_eval::decide_run(
        RunRows {
            rules,
            uml,
            builtins,
        },
        models,
        named.contract.is_some() || !named.rules.is_empty(),
    )
    .map_err(|gap| format!("eval could not prove the passing run: {gap:?}"))?;
    archkeel_report::render_ruling(models.ok(), named, evaluated, keep_links)
        .map_err(|error| error.to_string())
}

fn uml_gap(target: UmlTarget) -> Reason {
    Reason::Uml(match target {
        UmlTarget::Gap(gap) => gap,
        UmlTarget::Compare(found) => {
            let (entities, relationships, scopes) = found.counts();
            UmlGap::NotCompared {
                entities,
                relationships,
                scopes,
            }
        }
    })
}

/// The gaps of the run: each inside rule of a tree, the hold of a mounted root, and without a
/// model the reason of each rule of the contract. Without a contract, the contract is the gap.
pub(crate) fn named(
    contract: Option<&Contract>,
    models: Result<&ModelTree, Reason>,
    tree: Option<Tree>,
) -> Named {
    let Some(contract) = contract else {
        let missing = Reason::MissingInput(archkeel_model::Input::Contract);
        return Named {
            contract: Some(missing.to_string()),
            contract_kind: Some(archkeel_model::gap_kind(&missing)),
            ..Named::default()
        };
    };
    let tree = tree.unwrap_or_default();
    let mut rules: BTreeMap<String, Reason> = BTreeMap::new();
    let models = match models {
        Ok(models) => models,
        Err(reason) => {
            let root = contract
                .rules()
                .iter()
                .map(|rule| head_of(rule).id().as_text());
            for id in root.chain(tree.inside.iter().map(|(id, _)| id.as_str())) {
                rules.insert(id.to_owned(), reason.clone());
            }
            return Named {
                rules,
                ..Named::default()
            };
        }
    };
    // The second line after the proof: a tree whose mounts the models do not all hold never
    // passes a rule (AD-379, AD-385).
    let whole = models.mounts().len() == tree.mounts;
    Named {
        rules,
        notes: BTreeMap::new(),
        contract: None,
        contract_kind: None,
        hold: (!whole).then_some(Reason::Unsupported(Unsupported::TreeScope)),
        uml: None,
        fixed_runtime_load: None,
    }
}
