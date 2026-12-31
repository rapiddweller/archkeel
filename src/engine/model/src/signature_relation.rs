// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared signatures of the contract related to the observed entities of the symbol table.
//!
//! The Model only relates: it names, for each declared signature, which observed entity its binding
//! (`module:Name`) points at and whether that entity has a recorded signature. It maps no type and
//! compares nothing; Eval decides a verdict from the pairs.

use archkeel_contract::{DeclaredSignature, EntityKind};
use archkeel_facts::type_shape::Unproven;

use crate::graph::Graph;
use crate::missing_symbols::MissingSymbols;
use crate::modules::Module;
use crate::symbols::{Entity, Symbols};

/// What the symbol table holds for the binding of one declared signature.
#[derive(Debug)]
pub enum SignatureRelation<'a> {
    /// The declared signature states no binding: nothing can be related.
    BindingMissing,
    /// The reply has no usable symbol table, for this reason.
    NoSymbolTable(MissingSymbols<'a>),
    /// A binding is not solely proven (compiler configurations conflict, or a cross-module write
    /// matches the binding). `observed` carries the written definition when one exists so Eval can
    /// still report any mismatch (`FAIL > UNKNOWN`).
    UnprovenBinding {
        /// Why the binding evidence is insufficient.
        cause: Unproven,
        /// Configurations that contributed to this comparison.
        builds: Vec<String>,
        /// Source evidence for the competing declarations, unbuilt items, or writes.
        evidence: Vec<String>,
        /// The sole written definition when one exists alongside write uncertainty.
        observed: Option<&'a Entity>,
    },
    /// No defined entity has the qualified name of the binding.
    /// `complete_coverage` is true only when the target module was cleanly scanned with usable
    /// symbol facts and no collection gap, unread macro, or incomplete member inventory can hide
    /// the definition.
    NoObserved {
        /// True when absence is proven from complete declaration coverage of the target module.
        complete_coverage: bool,
        /// Evidence IDs citing the scanned target module or owning type when available.
        evidence: Vec<String>,
    },
    /// Several defined entities have the qualified name: the Model does not choose one.
    Ambiguous(Vec<&'a Entity>),
    /// The one entity has no recorded signature (`signature_complete` is false).
    ObservedIncomplete(&'a Entity),
    /// The one entity and its recorded signature.
    Matched(&'a Entity),
}

/// One declared signature and its relation.
#[derive(Debug)]
pub struct RelatedSignature<'a> {
    /// The declared signature, as the contract tree lists it.
    pub declared: &'a DeclaredSignature,
    /// What the symbol table holds for its binding.
    pub relation: SignatureRelation<'a>,
}

/// Relate each declared signature against a graph (supporting both single- and multi-profile runs).
pub(crate) fn relate_in_graph<'a>(
    declared: &'a [DeclaredSignature],
    graph: &'a Graph,
) -> Vec<RelatedSignature<'a>> {
    declared
        .iter()
        .map(|declared| RelatedSignature {
            declared,
            relation: relation_in_graph(declared.binding.as_deref(), graph),
        })
        .collect()
}

/// Relate each declared signature against a bare symbol table without module coverage context.
#[cfg(test)]
pub(crate) fn relate<'a>(
    declared: &'a [DeclaredSignature],
    symbols: Option<&'a Symbols>,
) -> Vec<RelatedSignature<'a>> {
    declared
        .iter()
        .map(|declared| RelatedSignature {
            declared,
            relation: relation_of(
                declared.binding.as_deref(),
                crate::missing_symbols::usable(symbols),
                None,
                true,
            ),
        })
        .collect()
}

fn evidence_for_binding<'a>(graph: &'a Graph, binding: &str) -> Option<&'a Graph> {
    if !graph.is_mixed() {
        return Some(graph);
    }
    let left = binding.split(':').next()?;
    if let Some(ev) = graph.evidence_of(left) {
        return Some(ev);
    }
    let module = graph
        .module_rows()
        .map(|(_, m)| m.name())
        .filter(|name| left.strip_prefix(name).is_some_and(|r| r.starts_with('.')))
        .max_by_key(|name| name.len())?;
    graph.evidence_of(module)
}

fn relation_in_graph<'a>(binding: Option<&str>, graph: &'a Graph) -> SignatureRelation<'a> {
    lookup_in_graph(binding, graph, true)
}

/// Relate one non-callable declaration (data type or constant) to observed entities in `graph`.
pub(crate) fn declaration_in_graph<'a>(
    binding: Option<&str>,
    graph: &'a Graph,
) -> SignatureRelation<'a> {
    lookup_in_graph(binding, graph, false)
}

/// The symbol table for `binding` (`module:Name` or module path) in single- or mixed-profile graphs.
pub(crate) fn declaration_symbols<'a>(
    graph: &'a Graph,
    binding: &str,
) -> Option<Result<&'a Symbols, MissingSymbols<'a>>> {
    evidence_for_binding(graph, binding).map(Graph::symbols)
}

fn lookup_in_graph<'a>(
    binding: Option<&str>,
    graph: &'a Graph,
    require_signature: bool,
) -> SignatureRelation<'a> {
    let Some(binding) = binding else {
        return SignatureRelation::BindingMissing;
    };
    let unseen = || SignatureRelation::NoObserved {
        complete_coverage: false,
        evidence: Vec::new(),
    };
    let Some(evidence) = evidence_for_binding(graph, binding) else {
        // One usable table is enough to say that no observed definition has the binding.
        let mut missing = None;
        for part in graph.evidence_all() {
            match part.symbols() {
                Ok(_) => return unseen(),
                Err(why) => missing = missing.or(Some(why)),
            }
        }
        return missing.map_or_else(unseen, SignatureRelation::NoSymbolTable);
    };
    relation_of(
        Some(binding),
        evidence.symbols(),
        Some(evidence),
        require_signature,
    )
}

fn relation_of<'a>(
    binding: Option<&str>,
    symbols: Result<&'a Symbols, MissingSymbols<'a>>,
    evidence: Option<&'a Graph>,
    require_signature: bool,
) -> SignatureRelation<'a> {
    let Some(binding) = binding else {
        return SignatureRelation::BindingMissing;
    };
    let symbols = match symbols {
        Ok(table) => table,
        Err(missing) => return SignatureRelation::NoSymbolTable(missing),
    };
    // `module:Name` names the entity `module.Name`; a binding with no module part names it as written.
    let qualified = binding.replacen(':', ".", 1);
    let mut found: Vec<&Entity> = symbols.definitions(&qualified).collect();
    if let Some(doors) = evidence.and_then(Graph::written_doors) {
        let index = &doors.publications;
        let unbuilt = binding
            .split_once(':')
            .and_then(|(module, _)| index.unbuilt.get(module));
        if let Some(result) = index.names.get(binding) {
            let entity = match result {
                Ok(id) => symbols.get(id.as_str()).filter(|entity| entity.defined),
                Err(conflict) => {
                    let mut evidence: Vec<_> = conflict
                        .definitions
                        .iter()
                        .filter_map(|id| symbols.get(id.as_str()))
                        .chain(found.iter().copied())
                        .flat_map(|entity| entity.evidence.iter().cloned())
                        .chain(unbuilt.into_iter().flatten().cloned())
                        .collect();
                    evidence.sort();
                    evidence.dedup();
                    return SignatureRelation::UnprovenBinding {
                        cause: conflict.cause,
                        builds: conflict.builds.clone(),
                        evidence,
                        observed: None,
                    };
                }
            };
            let Some(entity) = entity else {
                return SignatureRelation::UnprovenBinding {
                    cause: Unproven::MissingDefinition,
                    builds: Vec::new(),
                    evidence: Vec::new(),
                    observed: None,
                };
            };
            if !found.iter().any(|local| local.id == entity.id) {
                found.push(entity);
            }
        }
        if let Some(ids) = unbuilt {
            return SignatureRelation::UnprovenBinding {
                cause: Unproven::MissingCompilerEvidence,
                builds: Vec::new(),
                evidence: ids.clone(),
                observed: None,
            };
        }
    }
    match found.as_slice() {
        [] => {
            let (complete_coverage, ev) = evidence
                .map(|graph| missing_coverage(graph, symbols, binding))
                .unwrap_or((false, Vec::new()));
            SignatureRelation::NoObserved {
                complete_coverage,
                evidence: ev,
            }
        }
        [one] => {
            if let Some(evidence) = evidence.filter(|_| require_signature) {
                let writes = cross_module_writes(evidence, binding);
                if !writes.is_empty() {
                    return SignatureRelation::UnprovenBinding {
                        cause: Unproven::NotSole,
                        builds: Vec::new(),
                        evidence: writes,
                        observed: Some(one),
                    };
                }
            }
            if !require_signature || one.signature.is_some() {
                SignatureRelation::Matched(one)
            } else {
                SignatureRelation::ObservedIncomplete(one)
            }
        }
        _ => SignatureRelation::Ambiguous(found),
    }
}

/// Evidence IDs of imports targeting `binding`'s module and top-level name (or without a symbol)
/// at the exact site of an `EscapedWrite` gap, so cross-module replacements/deletes hold UNKNOWN.
fn cross_module_writes(evidence: &Graph, binding: &str) -> Vec<String> {
    let Some((module, member)) = binding.split_once(':') else {
        return Vec::new();
    };
    let name = member.split('.').next().unwrap_or(member);
    let prefix = archkeel_facts::vocab::RouteWithheld::EscapedWrite.as_str();
    let write_evidence: std::collections::HashSet<&str> = evidence
        .coverage_gaps()
        .iter()
        .filter(|gap| {
            gap.title
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with(':'))
        })
        .flat_map(|gap| gap.evidence.iter().map(String::as_str))
        .filter(|id| !id.is_empty())
        .collect();
    if write_evidence.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<String> = evidence
        .imports()
        .iter()
        .filter(|imp| imp.target_module() == module && imp.symbol().is_none_or(|sym| sym == name))
        .flat_map(|imp| imp.evidence().iter())
        .filter(|id| write_evidence.contains(id.as_str()))
        .cloned()
        .collect();
    hits.sort();
    hits.dedup();
    hits
}

fn find_module<'a>(graph: &'a Graph, name: &str) -> Option<&'a Module> {
    graph
        .module_rows()
        .find(|(_, row)| row.name() == name)
        .map(|(_, row)| row)
}

/// True when `module` has complete declaration coverage: usable symbol facts, no file read failure,
/// no coverage gap, no unread macro expansion, and no wildcard re-export/import hiding names.
fn module_declarations_complete(evidence: &Graph, symbols: &Symbols, module: &str) -> bool {
    if evidence
        .written_doors()
        .is_some_and(|doors| !doors.complete())
    {
        return false;
    }
    if !evidence.observed().analysis().symbol_facts || !evidence.observed().inventory_complete() {
        return false;
    }
    let has_gap = evidence.coverage_gaps().iter().any(|gap| {
        gap.whole || gap.module.as_deref() == Some(module) || gap.source.as_deref() == Some(module)
    });
    if has_gap {
        return false;
    }
    let has_macro_body = evidence
        .macro_bodies()
        .iter()
        .any(|(source, _)| source == module);
    if has_macro_body || symbols.has_unread_names(module) {
        return false;
    }
    let has_unnamed_pub = evidence
        .published()
        .unwrap_or(&[])
        .iter()
        .any(|item| !item.named && item.module == module);
    if has_unnamed_pub {
        return false;
    }
    let has_wildcard = evidence
        .imports()
        .iter()
        .any(|imp| imp.source_module() == module && imp.symbol() == Some("*"));
    !has_wildcard
}

fn missing_coverage(evidence: &Graph, symbols: &Symbols, binding: &str) -> (bool, Vec<String>) {
    let Some((left, right)) = binding.split_once(':') else {
        return (false, Vec::new());
    };
    if let Some(mod_row) = find_module(evidence, left) {
        if !right.contains('.') {
            let complete = module_declarations_complete(evidence, symbols, left);
            return (complete, vec![mod_row.evidence().to_owned()]);
        }
        let Some((owner_rel, _)) = right.rsplit_once('.') else {
            return (false, Vec::new());
        };
        let owner_qual = format!("{left}.{owner_rel}");
        let owners: Vec<&Entity> = symbols.definitions(&owner_qual).collect();
        return match owners.as_slice() {
            [] if !owner_rel.contains('.') => (
                module_declarations_complete(evidence, symbols, left),
                vec![mod_row.evidence().to_owned()],
            ),
            [owner] => {
                let complete = module_declarations_complete(evidence, symbols, left)
                    && symbols
                        .check_member_inventory(&owner.id, &[EntityKind::Method])
                        .is_ok();
                (complete, owner.evidence.clone())
            }
            _ => (false, Vec::new()),
        };
    }
    // `module.Type:method`: prove absence only when `left` is a defined owner in a cleanly scanned
    // module whose method inventory is complete.
    let owners: Vec<&Entity> = symbols.definitions(left).collect();
    let [owner] = owners.as_slice() else {
        return (false, Vec::new());
    };
    let Some(mod_row) = evidence
        .module_rows()
        .map(|(_, m)| m)
        .filter(|m| {
            left.strip_prefix(m.name())
                .is_some_and(|r| r.starts_with('.'))
        })
        .max_by_key(|m| m.name().len())
    else {
        return (false, Vec::new());
    };
    let complete = module_declarations_complete(evidence, symbols, mod_row.name())
        && symbols
            .check_member_inventory(&owner.id, &[EntityKind::Method])
            .is_ok();
    (complete, owner.evidence.clone())
}

#[cfg(test)]
#[path = "../tests/unit/signature_relation_tests.rs"]
mod tests;
