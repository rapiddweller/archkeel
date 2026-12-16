// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Contract matching above the reply inventory. Both the evaluator and scope proof use it (AD-408).

use archkeel_contract::{Contract, ContractMode, DecidedBy, ForbiddenConstruct, Rule};
use archkeel_facts::data::SelectorData;
use archkeel_facts::envelope::ConstructSupport;
use archkeel_facts::vocab::Status;

use crate::selection::{source_has_modules, unused_by_module, UnusedAllowance};
use archkeel_model::{in_scope, Cause, ConstructSite, Constructs, Graph, Model, Reason};

pub(crate) struct ConstructMatch<'a> {
    pub(crate) site: &'a ConstructSite,
    pub(crate) known: bool,
}

pub(crate) struct Assessment<'a> {
    pub(crate) matched: Vec<ConstructMatch<'a>>,
    pub(crate) matching_hold: Option<Reason>,
    pub(crate) holds: Vec<Reason>,
    pub(crate) unused: Vec<UnusedAllowance>,
    pub(crate) exceptions: std::collections::BTreeSet<String>,
}

#[cfg(feature = "test-rule-count")]
type RuleCounts = (usize, std::collections::BTreeMap<String, usize>);

#[cfg(feature = "test-rule-count")]
static ASSESSMENTS: std::sync::Mutex<Vec<(std::thread::ThreadId, usize)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(feature = "test-rule-count")]
static RULE_EXECUTIONS: std::sync::Mutex<Vec<(std::thread::ThreadId, RuleCounts)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(feature = "test-rule-count")]
pub(crate) fn assessment_count() -> usize {
    let tid = std::thread::current().id();
    let guard = match ASSESSMENTS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, count) in guard.iter() {
        if *owner == tid {
            return *count;
        }
    }
    0
}

#[cfg(feature = "test-rule-count")]
fn count_assessment() {
    let tid = std::thread::current().id();
    let mut guard = match ASSESSMENTS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, count) in guard.iter_mut() {
        if *owner == tid {
            *count += 1;
            return;
        }
    }
    guard.push((tid, 1));
}

#[cfg(feature = "test-rule-count")]
pub(crate) fn rule_execution_count() -> usize {
    let tid = std::thread::current().id();
    let guard = match RULE_EXECUTIONS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, (total, _)) in guard.iter() {
        if *owner == tid {
            return *total;
        }
    }
    0
}

#[cfg(feature = "test-rule-count")]
pub(crate) fn rule_execution_counts() -> std::collections::BTreeMap<String, usize> {
    let tid = std::thread::current().id();
    let guard = match RULE_EXECUTIONS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, (_, by_id)) in guard.iter() {
        if *owner == tid {
            return by_id.clone();
        }
    }
    std::collections::BTreeMap::new()
}

#[cfg(feature = "test-rule-count")]
pub(crate) fn record_rule_execution(id: &str) {
    let tid = std::thread::current().id();
    let mut guard = match RULE_EXECUTIONS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, (total, by_id)) in guard.iter_mut() {
        if *owner == tid {
            *total += 1;
            *by_id.entry(id.to_owned()).or_default() += 1;
            return;
        }
    }
    let mut by_id = std::collections::BTreeMap::new();
    by_id.insert(id.to_owned(), 1);
    guard.push((tid, (1, by_id)));
}

/// Only an equally strict rule in the same scope can replace a default. A selector,
/// prefix or group waiver cannot grant a default permission.
fn covers(model: &Model, written: &ForbiddenConstruct, default: &ForbiddenConstruct) -> bool {
    if written.source() != default.source()
        || written.selector().is_some()
        || !written.allowed_sources().is_empty()
        || !default
            .constructs()
            .iter()
            .all(|kind| written.constructs().contains(kind))
    {
        return false;
    }
    written.exact_sources().is_empty()
        || (written.constructs().len() == 1
            && *written.head().decided_by() == DecidedBy::Architect
            && written.exact_sources().iter().all(|owner| {
                in_scope(owner.as_text(), written.source().as_text())
                    && model.graph().constructs().unique_callable(owner.as_text())
            }))
}

pub(crate) fn observational(contract: &Contract) -> bool {
    contract.contract_mode() == &Some(ContractMode::Structural)
}

/// The same rule set must supply both the individual decisions and the run proof.
pub(crate) fn rules(model: &Model) -> impl Iterator<Item = &Rule> {
    let written = model.contract().rules();
    let remaining = model.default_rules().iter().filter(|rule| {
        let Rule::ForbiddenConstruct(default) = rule else {
            return true;
        };
        !observational(model.contract())
            && !written.iter().any(
                |r| matches!(r, Rule::ForbiddenConstruct(spec) if covers(model, spec, default)),
            )
    });
    written.iter().chain(remaining)
}

struct Work(usize);

impl Work {
    fn charge(&mut self, count: usize) -> Result<(), Reason> {
        self.0 = self
            .0
            .checked_sub(count)
            .ok_or(Reason::TooManyRows("construct work"))?;
        Ok(())
    }
}

/// A generated rule reads only the profile that supplied it, even for nested namespaces.
pub(crate) fn graph<'m>(model: &'m Model, rule: &ForbiddenConstruct) -> Option<&'m Graph> {
    match rule.origin_profile() {
        Some(profile) => model.graph().profile_graph(profile),
        None => Some(model.graph()),
    }
}

/// Matching forbidden sites and any work limit. A limit keeps all matches already observed.
pub(crate) fn assess<'a>(model: &'a Model, rule: &ForbiddenConstruct) -> Assessment<'a> {
    #[cfg(feature = "test-rule-count")]
    count_assessment();
    let Some(graph) = graph(model, rule) else {
        return Assessment {
            holds: vec![Cause::Receipt("the construct profile is absent").into()],
            matched: Vec::new(),
            matching_hold: None,
            unused: Vec::new(),
            exceptions: Default::default(),
        };
    };
    let inventory = graph.constructs();
    let mut work = Work(4_000_000);
    let cost = 1usize
        .saturating_add(rule.allowed_sources().len())
        .saturating_add(rule.exact_sources().len())
        .saturating_add(rule.constructs().len())
        .saturating_add(rule.allowed_type_ignores().len());
    let mut found = Vec::new();
    let mut subjects = Vec::new();
    let mut exceptions = std::collections::BTreeSet::new();
    let mut selected_subject = false;
    let mut matching_hold = None;
    let tracks_allowances = !rule.allowed_sources().is_empty()
        || !rule.exact_sources().is_empty()
        || !rule.allowed_type_ignores().is_empty();
    let grants = !rule.exact_sources().is_empty()
        && model.default_rules().iter().any(
            |r| matches!(r, Rule::ForbiddenConstruct(default) if covers(model, rule, default)),
        );
    for site in &inventory.sites {
        if let Err(hold) = work.charge(cost.saturating_add(site.owner.len())) {
            matching_hold = Some(hold);
            break;
        }
        if !in_scope(owner(site), rule.source().as_text()) || !inventory.covers_owner(&site.owner) {
            continue;
        }
        let selected = !rule
            .allowed_sources()
            .iter()
            .any(|a| in_scope(owner(site), a.as_text()))
            && !rule
                .exact_sources()
                .iter()
                .any(|a| a.as_text() == owner(site));
        let (matched, subject) = match (rule.selector(), &site.selector) {
            (Some(selector), Some(data)) => selector_match(selector, data),
            (None, None) => (
                rule.constructs()
                    .iter()
                    .any(|c| c.word() == site.construct)
                    .then_some(true),
                false,
            ),
            _ => (None, false),
        };
        selected_subject |= selected && subject;
        let Some(known) = matched else {
            continue;
        };
        if known && !selected && grants {
            exceptions.insert(owner(site).to_owned());
        }
        if tracks_allowances {
            subjects.push(site);
        }
        if selected && (rule.selector().is_some() || !allowed_ignore(rule, site)) {
            found.push(ConstructMatch { site, known });
        }
    }
    let mut holds = Vec::new();
    let receipt = receipt(
        graph,
        rule,
        (&found, matching_hold.as_ref(), selected_subject),
        &mut holds,
    );
    holds.extend(receipt.err());
    let unused = if holds.is_empty() && matching_hold.is_none() {
        unused_construct_allowances(graph, rule, &subjects)
    } else {
        Vec::new()
    };
    Assessment {
        matched: found,
        matching_hold,
        holds,
        unused,
        exceptions,
    }
}

/// The coverage of the selected construct inventory.
fn receipt(
    graph: &Graph,
    rule: &ForbiddenConstruct,
    selected: (&[ConstructMatch<'_>], Option<&Reason>, bool),
    holds: &mut Vec<Reason>,
) -> Result<(), Reason> {
    let inventory = graph.constructs_under(rule.source().as_text());
    holds.extend(inventory.limit.iter().cloned());
    let mut work = Work(4_000_000);
    let modules = graph.module_count();
    work.charge(inventory.symbols().len().saturating_add(modules))?;
    if inventory.limit.is_none()
        && !source_has_modules(graph, rule.source().as_text())
        && !inventory
            .symbols()
            .any(|name| in_scope(name, rule.source().as_text()))
    {
        holds.push(Reason::NoSubjects);
    }
    for construct in rule.constructs() {
        work.charge(archkeel_facts::vocab::Signal::ALL.len())?;
        let name = construct.word();
        let signal = archkeel_facts::vocab::Signal::ALL
            .iter()
            .any(|s| s.construct() == Some(String::as_str(&name)));
        let measured = if signal {
            inventory.signals_measured
        } else {
            inventory.constructs_measured
        };
        if !measured {
            holds.push(Cause::Receipt("the construct record section is not measured").into());
        }
        work.charge(inventory.capabilities.len().saturating_add(1))?;
        let support = inventory
            .capabilities
            .iter()
            .find(|(reported, _)| reported == &name);
        if !matches!(
            support,
            Some((_, ConstructSupport::Supported | ConstructSupport::Decided))
        ) {
            holds.push(Cause::Receipt("construct absence is not completely observed").into());
        }
        // A form in a module that the rule judges can hide a site, though the survey is `supported`.
        let mut hidden = inventory
            .unseen
            .iter()
            .filter(|(owner, hidden)| *hidden == name && judges_unseen(graph, rule, owner))
            .map(|(owner, _)| owner.as_str())
            .collect::<Vec<_>>();
        hidden.sort_unstable();
        holds.extend(
            hidden
                .into_iter()
                .map(|owner| Cause::UnseenForm(format!("{name} in {owner}")).into()),
        );
    }
    if rule.selector().is_some() {
        selector_receipt(&inventory, graph, rule, &mut work, selected, holds)?;
    }
    Ok(())
}

/// Return the finding match and whether this site proves a selected subject exists.
pub(super) fn selector_match(
    selector: &archkeel_contract::ConstructSelector,
    data: &SelectorData,
) -> (Option<bool>, bool) {
    let wrong_receiver = data
        .receiver_type
        .as_deref()
        .is_some_and(|r| r != selector.receiver().as_text());
    let wrong_member = selector.member().as_ref().is_some_and(|member| {
        data.member.as_ref() != Some(member)
            && !(data.member.is_none() && data.status == Status::Unknown)
    });
    if data.selector_role.as_str() != selector.role().word() || wrong_receiver || wrong_member {
        return (None, false);
    }
    let known = data.status == Status::Decided
        && data.receiver_type.as_deref() == Some(selector.receiver().as_text());
    let conflict = selector.literal().is_some()
        && data.literal.is_some()
        && selector.literal() != &data.literal;
    let literal_matches = selector.literal().is_none() || selector.literal() == &data.literal;
    // A proven different literal is a selected subject too.
    let subject = known && data.member == *selector.member();
    (
        (!(known && conflict)).then_some(known && literal_matches),
        subject,
    )
}

fn selector_receipt(
    inventory: &Constructs,
    graph: &Graph,
    rule: &ForbiddenConstruct,
    work: &mut Work,
    (matches, hold, selected_subject): (&[ConstructMatch<'_>], Option<&Reason>, bool),
    holds: &mut Vec<Reason>,
) -> Result<(), Reason> {
    let complete = graph
        .evidence_under(rule.source().as_text())
        .iter()
        .all(|graph| {
            graph.observed().construct_selectors() && graph.observed().inventory_complete()
        });
    if !complete {
        holds.push(Cause::Receipt("the selector inventory is not complete").into());
    }
    let unresolved = matches.iter().any(|m| !m.known);
    if unresolved {
        holds.push(Cause::Receipt("unresolved selected identity").into());
    }
    // An incomplete inventory or unresolved identity cannot establish absence.
    if !complete || hold.is_some() || unresolved || inventory.limit.is_some() {
        return Ok(());
    }
    let cost = graph
        .module_count()
        .saturating_add(rule.allowed_sources().len())
        .saturating_add(rule.exact_sources().len())
        .saturating_add(1);
    work.charge(inventory.sites.len().saturating_mul(cost))?;
    if !selected_subject {
        holds.push(Cause::Receipt("no selected subject was observed").into());
    }
    Ok(())
}

/// The module or function that owns the site.
fn owner(site: &ConstructSite) -> &str {
    site.owner.split(':').next().unwrap_or_default()
}

/// Whether the rule judges a form that can hide a site in `module`. The uncertainty is module-wide, so
/// a source that names a symbol of the module overlaps it; an exemption frees it only for the module.
fn judges_unseen(graph: &Graph, rule: &ForbiddenConstruct, module: &str) -> bool {
    let source = rule.source().as_text();
    let overlaps = in_scope(module, source) || in_scope(source, module);
    overlaps
        && graph.constructs().covers_owner(module)
        && !rule
            .allowed_sources()
            .iter()
            .any(|a| in_scope(module, a.as_text()))
        && !rule.exact_sources().iter().any(|a| a.as_text() == module)
}

fn allowed_ignore(rule: &ForbiddenConstruct, site: &ConstructSite) -> bool {
    ignores_at(rule, site).next().is_some()
}

/// The positions of the `allowed_type_ignores` entries that name the site.
fn ignores_at<'r>(
    rule: &'r ForbiddenConstruct,
    site: &'r ConstructSite,
) -> impl Iterator<Item = usize> + 'r {
    let data = site
        .signal
        .as_ref()
        .filter(|_| site.construct == "type_ignore");
    rule.allowed_type_ignores()
        .iter()
        .enumerate()
        .filter(move |(_, a)| {
            data.is_some_and(|data| {
                data.qualified_name.as_deref() == Some(a.qualified_name().as_text())
                    && data.line.and_then(|n| u64::try_from(n).ok()) == Some(*a.line())
                    && data.statement.as_deref() == Some(a.statement().as_str())
                    && data.tag.as_deref() == Some(a.tag().as_str())
            })
        })
        .map(|(at, _)| at)
}

/// The exception entries of a rule that name no site that it judges (AD-1070). A rule whose
/// receipt is not complete, or that judges no site, reports none: an unread site can be the one.
fn unused_construct_allowances(
    graph: &Graph,
    rule: &ForbiddenConstruct,
    sites: &[&ConstructSite],
) -> Vec<UnusedAllowance> {
    if sites.is_empty() {
        return Vec::new();
    }
    let owners: Vec<&str> = sites.iter().map(|site| owner(site)).collect();
    let (allowed, exact) = (rule.allowed_sources(), rule.exact_sources());
    // An entry that names code with a form that can hide a site is not unused: the site can be there.
    let words: Vec<String> = rule
        .constructs()
        .iter()
        .copied()
        .map(archkeel_contract::ConstructKind::word)
        .collect();
    let unseen = &graph.constructs().unseen;
    let hidden = |entry: &str| {
        unseen.iter().any(|(module, hidden)| {
            words.contains(hidden) && (in_scope(module, entry) || in_scope(entry, module))
        })
    };
    let mut found: Vec<_> = unused_by_module(allowed, exact, &owners)
        .filter(|item| !hidden(&item.entry))
        .collect();
    let used: Vec<usize> = sites
        .iter()
        .flat_map(|site| ignores_at(rule, site))
        .collect();
    let ignores = rule.allowed_type_ignores().iter().enumerate();
    found.extend(
        ignores
            .filter(|(at, _)| !used.contains(at))
            .map(|(index, ignore)| {
                let entry = format!("{}:{}", ignore.qualified_name().as_text(), ignore.line());
                UnusedAllowance {
                    field: "allowed_type_ignores",
                    index,
                    entry,
                }
            }),
    );
    found
}
