// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Evaluate the rules once and give their outcomes to sections and the ruling.

use std::collections::{BTreeMap, BTreeSet};

use crate::requested_sections::Section;
use archkeel_contract::{head_of, Contract, RuleKind};
use archkeel_eval::RunRows;
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, Graph, ModelTree, Reason, Unsupported};
use archkeel_report::{Named, Ruling};

use crate::contract::Usable;
use crate::sections::{self, SectionAnswer};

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

/// The report and section rows from one evaluation.
pub(crate) struct Ruled {
    pub(crate) ruling: Ruling,
    pub(crate) links: BTreeMap<String, BTreeSet<String>>,
    pub(crate) sections: Vec<SectionAnswer>,
}

/// Missing inputs for the base comparison and source coverage.
#[derive(Default)]
pub(crate) struct Holds {
    pub(crate) base: Option<String>,
    pub(crate) excluded_tests: Option<(Option<String>, String)>,
}

pub(crate) fn ruling(
    models: Result<&ModelTree, &Reason>,
    graph: Result<&Graph, Reason>,
    mut named: Named,
    holds: Holds,
    keep_links: bool,
    requested: &[Section],
) -> Result<Ruled, String> {
    if let Some(why) = holds.base {
        named.rules.insert(
            "base".to_owned(),
            Cause::InputHold(GapKind::Base, why).into(),
        );
    }
    let test_scope = holds.excluded_tests.map(|(part, why)| {
        let reason = Reason::from(Cause::InputHold(GapKind::ImplicitTestExclusion, why));
        let id = part.map_or_else(
            || "source_scope".to_owned(),
            |part| format!("source_scope/{part}"),
        );
        named.rules.insert(id, reason.clone());
        reason
    });
    let rules: Vec<_> = models
        .ok()
        .into_iter()
        .flat_map(ModelTree::models)
        .map(|model| {
            let outcomes =
                archkeel_eval::evaluate_scanned(model, named.hold.as_ref(), test_scope.as_ref());
            (model, outcomes)
        })
        .collect();
    let sections = sections::answer(
        (graph, models.map(ModelTree::root).map_err(Clone::clone)),
        &rules,
        requested,
    );
    let uml = named.uml.take().map(|(id, target)| {
        let result = models
            .map(|tree| archkeel_eval::decide_uml(tree, &target, test_scope.as_ref()))
            .map_err(Clone::clone);
        (id, result)
    });
    let builtins = named.fixed_runtime_load.as_ref().map(|rule| {
        (
            archkeel_eval::windows_accepted(models, rule, test_scope.as_ref()),
            archkeel_eval::fixed_runtime_load(models, rule, test_scope.as_ref()),
        )
    });
    if models.is_ok()
        && named.contract.is_none()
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
        named.contract.is_some(),
        &named.rules,
        test_scope.as_ref(),
    )
    .map_err(|gap| format!("eval could not prove the passing run: {gap:?}"))?;
    let (ruling, links) = archkeel_report::render_ruling(models.ok(), named, evaluated, keep_links)
        .map_err(|error| error.to_string())?;
    Ok(Ruled {
        ruling,
        links,
        sections,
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
