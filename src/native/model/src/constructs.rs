// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reply's construct inventory, below the graph and contract matching (AD-408).

use crate::ownership;
use archkeel_facts::data::{SelectorData, SignalData};
use archkeel_facts::envelope::{ConstructSupport, Facts};
use archkeel_facts::vocab::Kind;
use archkeel_facts::{CommonData, ConstructFact, FactData, Record, Section};

use crate::reason::Reason;

/// One original observation. No rule result or completeness claim is stored here.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstructSite {
    /// The id of the site.
    pub id: String,
    /// The component that owns the site.
    pub owner: String,
    /// The name of the construct that the site observes.
    pub construct: String,
    /// The evidence rows of the observation.
    pub evidence: Vec<String>,
    /// The typing signal of the observation, if present.
    pub signal: Option<SignalData>,
    /// The selector identity evidence of the observation, if present.
    pub selector: Option<SelectorData>,
}

/// The construct and symbol inventory of the reply, before contract selection.
#[derive(Clone, Debug, Default)]
pub struct Constructs {
    /// The observations read from the reply.
    pub sites: Vec<ConstructSite>,
    /// The module and the construct of each form that can hide a site there (#1537).
    pub unseen: Vec<(String, String)>,
    modules: std::collections::HashSet<String>,
    // A duplicated qualified name cannot prove the identity of a callable.
    symbols: std::collections::BTreeMap<String, Option<Kind>>,
    /// The producer's support for each construct.
    pub capabilities: Vec<(String, ConstructSupport)>,
    /// The producer supplied the construct section.
    pub constructs_measured: bool,
    /// The producer supplied the typing signal section.
    pub signals_measured: bool,
    /// The reason the inventory is partial, if collection stopped.
    pub limit: Option<Reason>,
}

/// One bounded walk over input. Exhaustion withholds the receipt and the verdict.
pub(crate) struct Work(pub(crate) usize);

impl Work {
    pub(crate) fn charge(&mut self, count: usize) -> Result<(), Reason> {
        self.0 = self
            .0
            .checked_sub(count)
            .ok_or(Reason::TooManyRows("construct work"))?;
        Ok(())
    }
}

/// The strictness of the support of one construct kind: the stricter reading wins when parts of one profile differ.
/// Unsupported is stricter than Partial, which is stricter than a collector's own decision, which is stricter than
/// a full reading.
fn strictness(support: ConstructSupport) -> u8 {
    match support {
        ConstructSupport::Unsupported => 3,
        ConstructSupport::Partial => 2,
        ConstructSupport::Decided => 1,
        ConstructSupport::Supported => 0,
    }
}

/// Record the support of a kind; a kind that is already recorded keeps the stricter of the two supports.
fn keep_stricter(
    held: &mut Vec<(String, ConstructSupport)>,
    kind: String,
    support: ConstructSupport,
) {
    match held.iter_mut().find(|(known, _)| *known == kind) {
        Some((_, current)) => {
            if strictness(support) > strictness(*current) {
                *current = support;
            }
        }
        None => held.push((kind, support)),
    }
}

impl Constructs {
    /// The construct evidence of the parts of one profile, united. The observations are keyed by module, and module
    /// names are unique across parts (`distinct_modules`), so the lists are concatenated. A kind that the parts support
    /// differently takes the stricter support; each measured flag holds only when every part measured; the first limit
    /// in part order stays, since any limit stops an inventory.
    pub(crate) fn joined(parts: Vec<Constructs>) -> Self {
        let mut joined = Constructs {
            constructs_measured: true,
            signals_measured: true,
            ..Constructs::default()
        };
        for part in parts {
            joined.modules.extend(part.modules);
            joined.sites.extend(part.sites);
            joined.unseen.extend(part.unseen);
            for (name, kind) in part.symbols {
                joined
                    .symbols
                    .entry(name)
                    .and_modify(|k| *k = None)
                    .or_insert(kind);
            }
            for (kind, support) in part.capabilities {
                keep_stricter(&mut joined.capabilities, kind, support);
            }
            joined.constructs_measured &= part.constructs_measured;
            joined.signals_measured &= part.signals_measured;
            joined.limit = joined.limit.take().or(part.limit);
        }
        joined
    }

    pub(crate) fn derive(facts: &Facts, modules: &std::collections::HashSet<&str>) -> Self {
        let mut found = Self::default();
        found
            .modules
            .extend(modules.iter().map(|name| (*name).to_owned()));
        found.limit = found.collect(facts, Work(4_000_000)).err();
        found
    }

    fn collect(&mut self, facts: &Facts, mut work: Work) -> Result<(), Reason> {
        for capability in &facts.capabilities.constructs {
            work.charge(1)?;
            self.capabilities
                .push((capability.name.clone(), capability.status));
        }
        for section in &facts.sections {
            work.charge(1)?;
            collect(self, section, &mut work)?;
        }
        work.charge(self.sites.len().saturating_mul(32))?;
        self.sites.sort_by_key(|site| site.signal.is_none());
        Ok(())
    }

    /// An owner is a scanned module or a dotted descendant of one.
    pub fn covers_owner(&self, owner: &str) -> bool {
        self.modules.contains(owner)
            || owner
                .match_indices('.')
                .any(|(i, _)| self.modules.contains(&owner[..i]))
    }

    /// An unambiguous method or function, distinct from every module and class.
    pub fn unique_callable(&self, name: &str) -> bool {
        self.limit.is_none()
            && !self.modules.contains(name)
            && matches!(
                self.symbols.get(name),
                Some(Some(Kind::Function | Kind::Method))
            )
    }

    /// Class and callable names validated against their physical modules.
    pub fn symbols(&self) -> impl ExactSizeIterator<Item = &str> {
        self.symbols.keys().map(String::as_str)
    }
}

#[cfg(test)]
#[test]
fn inventory_exhaustion_keeps_the_construct_already_read() -> Result<(), Box<dyn std::error::Error>>
{
    let mut facts = crate::edges::tests::golden().ok_or("golden reply")?.facts;
    let first: Record<ConstructFact> = serde_json::from_value(serde_json::json!({
        "id": "CONSTRUCT-first", "evidence_class": "FACT", "area": "constructs",
        "kind": "assert_statement", "title": "assert", "subjects": [],
        "evidence_ids": [], "fact_ids": [],
        "data": {"owner": "shop", "construct": "assert"}
    }))?;
    let mut second = first.clone();
    second.id = archkeel_facts::ids::FactId::new("CONSTRUCT-second");
    facts.capabilities.constructs.clear();
    facts.sections = vec![Section::Constructs(vec![first, second])];
    let mut inventory = Constructs::default();
    assert_eq!(
        inventory.collect(&facts, Work(2)),
        Err(Reason::TooManyRows("construct work"))
    );
    assert_eq!(inventory.sites.len(), 1);
    assert_eq!(inventory.sites[0].id, "CONSTRUCT-first");
    Ok(())
}

fn collect(found: &mut Constructs, section: &Section, work: &mut Work) -> Result<(), Reason> {
    match section {
        Section::Constructs(records) => {
            found.constructs_measured = true;
            for record in records {
                work.charge(record.evidence_ids.len().saturating_add(1))?;
                if let ConstructFact::UnseenForm(data) = &record.data {
                    found
                        .unseen
                        .push((data.owner.clone(), data.construct.clone()));
                    continue;
                }
                if let Some(site) = construct(record) {
                    found.sites.push(site);
                }
            }
        }
        Section::TypingSignals(records) => {
            found.signals_measured = true;
            for record in records {
                let data = record.data.data();
                work.charge(record.evidence_ids.len().saturating_add(1))?;
                work.charge(data.positions.as_ref().map_or(0, Vec::len))?;
                if let Some(name) = record.kind().construct() {
                    found
                        .sites
                        .push(site(record, name, &data.owner, Some(data.clone()), None));
                }
            }
        }
        Section::Symbols(records) => {
            for record in records {
                work.charge(1)?;
                if !matches!(
                    record.data.kind(),
                    Kind::Class | Kind::Function | Kind::Method
                ) {
                    continue;
                }
                let fields = record.data.fields();
                let (Some(Some(module)), Some(name)) = (fields.module, fields.qualified_name)
                else {
                    continue;
                };
                if found.modules.contains(module) && ownership::in_scope(name, module) {
                    found
                        .symbols
                        .entry(name.to_owned())
                        .and_modify(|k| *k = None)
                        .or_insert(Some(record.data.kind()));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn site<D>(
    record: &Record<D>,
    construct: &str,
    owner: &str,
    signal: Option<SignalData>,
    selector: Option<SelectorData>,
) -> ConstructSite {
    ConstructSite {
        id: record.id.as_str().to_owned(),
        owner: owner.to_owned(),
        construct: construct.to_owned(),
        evidence: record
            .evidence_ids
            .iter()
            .map(|e| e.as_str().to_owned())
            .collect(),
        signal,
        selector,
    }
}

fn construct(record: &Record<ConstructFact>) -> Option<ConstructSite> {
    let selector = match &record.data {
        ConstructFact::ConstructSelector(data) => Some(data.clone()),
        _ => None,
    };
    let fields = record.data.fields();
    Some(site(
        record,
        record.kind().construct()?,
        fields.owner?,
        None,
        selector,
    ))
}
