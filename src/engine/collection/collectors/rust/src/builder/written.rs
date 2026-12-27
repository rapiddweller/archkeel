// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::door::{SourceTarget, Unavailability, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::type_shape::{Binding, TypeShape, Unproven};
use archkeel_facts::{FactData, SymbolFact};

use crate::builder::{Builder, PlatformSites};
use crate::modules::Index;
use crate::site::Site;
use crate::tree::{Declared, Module};
use crate::type_reach_macros::MacroCalls;
use crate::type_reach_written::{
    declaration, CompilerBinding, CompilerShape, Declaration, Definitions, TypeLocation, Written,
};

impl Builder {
    /// Only a platform row that the report shows can cover a file.
    pub(crate) fn cover_unopened(&mut self, declared: &Declared, platform: &PlatformSites) {
        if let Some(examined) = &mut self.examined_macros {
            examined.unopened = unopened(declared, platform, &examined.opened());
        }
    }

    pub(crate) fn written_sites(
        &mut self,
        index: &Index<'_>,
        modules: &[Module],
        orphans: &[String],
        test_features: &BTreeMap<String, BTreeSet<String>>,
    ) -> (WrittenSites, PlatformSites) {
        let selected = modules.iter().map(|module| module.rel.as_str()).collect();
        let mut facts = std::mem::take(&mut self.type_reach);
        let mut result = WrittenSites {
            unavailable: self.facts_missing,
            complete: !facts.is_empty(),
            configurations: Vec::new(),
            platform_coverage: Vec::new(),
        };
        let mut parsed = Vec::new();
        let definitions = self.declarations();
        for facts in &mut facts {
            let checked = std::mem::take(&mut facts.written);
            let analysis = facts.analysis_written.take();
            // No analysis for a configuration leaves the inventory partial: release can see more doors.
            result.complete &= analysis.is_some();
            let config = &facts.configuration;
            let check = (config.cfg_name(), checked);
            let release = analysis.map(|written| (config.analysis_name(), written));
            for (name, written) in std::iter::once(check).chain(release) {
                let (mut configuration, complete) = written.resolve(
                    &name,
                    &selected,
                    index,
                    &mut self.evidence,
                    &mut self.gaps,
                    &definitions,
                );
                mark_target_uses(index, &mut configuration.sites);
                result.complete &= complete;
                result.configurations.push(configuration);
                parsed.push(written);
            }
        }
        // An item that no configuration builds was not examined (AD-2406): a platform condition is
        // listed, test code is outside the scope, any other condition holds the rules over its module.
        let complete = result.complete;
        let no_features = BTreeMap::new();
        let checked_features = if complete {
            test_features
        } else {
            &no_features
        };
        let (platform, other) = Written::unbuilt(&parsed, checked_features);
        let mut sites = PlatformSites::default();
        for written in &parsed {
            sites.built.extend(written.built_platform());
        }
        for (gap, column) in platform
            .into_iter()
            .filter(|(gap, _)| selected.contains(gap.file.as_str()))
        {
            if complete {
                sites.excluded.insert((gap.file.clone(), gap.line, column));
            }
            result.platform_coverage.push(gap);
        }
        for (file, line, column, end_line, cfg) in other {
            let Some(owner) = modules.iter().find(|module| module.rel == file) else {
                continue;
            };
            let evidence = self.cite(
                &file,
                &Site {
                    line,
                    column,
                    end_line,
                    excerpt: cfg,
                },
            );
            if let Some(first) = result.configurations.first_mut() {
                first.sites.push(archkeel_facts::door::Site {
                    source: owner.module.clone(),
                    target_kind: None,
                    other_crate: false,
                    evidence,
                    identity: None,
                    used: Use::Unresolved(UnresolvedCause::OutsideConfiguration),
                });
                first.sites.sort_unstable();
            }
        }
        // Without a complete inventory each rule over it is held already.
        self.examined_macros =
            complete.then(|| MacroCalls::examine(parsed.iter().map(|one| &one.macro_calls)));
        self.orphan_sites(modules, orphans, &mut result);
        self.attach_signature_types(index, &parsed, &definitions);
        (result, sites)
    }

    /// A file in no module tree: its nearest module by directory holds the rules that read it.
    fn orphan_sites(&mut self, modules: &[Module], orphans: &[String], result: &mut WrittenSites) {
        for rel in orphans {
            let nearest = modules
                .iter()
                .filter(|module| within(rel, dirname(&module.rel)))
                .max_by_key(|module| dirname(&module.rel).len());
            let (Some(owner), Some(first)) = (nearest, result.configurations.first_mut()) else {
                result.complete = false;
                continue;
            };
            let evidence = self.cite(
                rel,
                &Site {
                    line: 1,
                    column: 0,
                    end_line: 1,
                    excerpt: String::new(),
                },
            );
            first.sites.push(archkeel_facts::door::Site {
                source: owner.module.clone(),
                target_kind: None,
                other_crate: false,
                evidence,
                identity: None,
                used: Use::Unresolved(UnresolvedCause::OutsideModuleTree),
            });
            first.sites.sort_unstable();
        }
    }

    fn attach_signature_types(
        &mut self,
        index: &Index<'_>,
        written: &[Written],
        definitions: &Definitions,
    ) {
        if self.facts_missing == Some(Unavailability::NotConfigured) {
            return;
        }
        let mut positions: BTreeMap<_, Option<(&CompilerShape, Option<u8>)>> = BTreeMap::new();
        for receipt in written.iter().flat_map(|facts| &facts.signature_types) {
            let Some(module) = index.compiler_owner(&receipt.module, &receipt.at.0) else {
                continue;
            };
            let observation = (&receipt.shape, receipt.error_index);
            positions
                .entry((module, receipt.at.clone()))
                .and_modify(|previous| *previous = previous.filter(|known| *known == observation))
                .or_insert(Some(observation));
        }
        for row in &mut self.symbols {
            let Some(call) = row.callable_mut() else {
                continue;
            };
            let at = |id: &archkeel_facts::ids::EvidenceId, syntax: Option<&TypeShape>| {
                let site = self.evidence.get(id.as_str())?;
                let observed = positions.get(&(call.module.as_str().to_owned(), start(site)));
                Some(signature_shape(site, observed, index, definitions, syntax))
            };
            for parameter in &mut call.parameters {
                parameter.shape = parameter
                    .annotation_evidence_id
                    .as_ref()
                    .and_then(|id| at(id, parameter.shape.as_ref()))
                    .map(|(shape, _)| shape);
            }
            if let Some((shape, error)) = call
                .returns_evidence_id
                .as_ref()
                .and_then(|id| at(id, call.returns_shape.as_ref()))
            {
                call.returns_shape = Some(shape);
                call.returns_error_index = error;
            }
        }
    }
    fn declarations(&self) -> Definitions {
        let mut definitions = BTreeMap::new();
        for row in &self.symbols {
            let is_type = match row.payload() {
                SymbolFact::Class(_) | SymbolFact::TypeAlias(_) => true,
                SymbolFact::Function(_)
                | SymbolFact::Constant(_)
                | SymbolFact::StaticConstant(_) => false,
                _ => continue,
            };
            let fields = row.payload().fields();
            let (Some(Some(module)), Some(target), Some(site)) = (
                fields.module,
                fields.qualified_name,
                row.evidence_ids
                    .first()
                    .and_then(|id| self.evidence.get(id.as_str())),
            ) else {
                continue;
            };
            definitions
                .entry((module.to_owned(), start(site)))
                .and_modify(|value| *value = None)
                .or_insert_with(|| {
                    Some(Declaration {
                        id: row.fact_id().clone(),
                        type_name: is_type.then(|| target.to_owned()),
                    })
                });
        }
        definitions
    }
}

fn start(site: &Evidence) -> TypeLocation {
    (site.file.clone(), site.line, site.column)
}

fn signature_shape(
    site: &Evidence,
    observed: Option<&Option<(&CompilerShape, Option<u8>)>>,
    index: &Index<'_>,
    definitions: &Definitions,
    syntax: Option<&TypeShape>,
) -> (TypeShape, Option<u8>) {
    let unknown = |cause| {
        (
            TypeShape::Named {
                text: site.excerpt.clone(),
                binding: Binding::Unproven { cause },
            },
            None,
        )
    };
    let Some(observed) = observed else {
        return unknown(Unproven::MissingCompilerEvidence);
    };
    let Some((shape, error)) = observed else {
        return unknown(Unproven::NotSole);
    };
    let shape = fact_shape(shape, index, definitions);
    if shape.text() != site.excerpt {
        return unknown(Unproven::MissingCompilerEvidence);
    }
    (measured(shape, syntax), *error)
}

/// The compiler supplies bindings. Its receipt omits tuple structure and collapses slices.
fn measured(mut shape: TypeShape, syntax: Option<&TypeShape>) -> TypeShape {
    use crate::scan::signature::normalized;
    if let Some(TypeShape::Collection {
        family,
        name,
        args,
        text,
        ..
    }) = syntax
    {
        if let ("slice", [element]) = (name.as_str(), args.as_slice()) {
            if let TypeShape::Named { text, .. } | TypeShape::Applied { text, .. } = &mut shape {
                element.text().clone_into(text);
            }
            return TypeShape::Collection {
                text: text.clone(),
                family: *family,
                name: name.clone(),
                args: vec![measured(shape, Some(element))],
                open_end: false,
            };
        }
    }
    match shape {
        TypeShape::Named {
            ref binding,
            ref text,
        } => match binding {
            Binding::Unproven {
                cause: Unproven::UnsupportedForm,
            } => match syntax {
                Some(
                    ty @ TypeShape::Collection {
                        family: archkeel_facts::type_shape::Family::Tuple,
                        ..
                    },
                ) => ty.clone(),
                Some(ty @ TypeShape::Primitive { name, .. }) if name == "unit" => ty.clone(),
                _ => shape,
            },
            Binding::Builtin { target } | Binding::Imported { target } => {
                normalized(text, target, Vec::new()).unwrap_or(shape)
            }
            _ => shape,
        },
        TypeShape::Applied { text, head, args } => {
            let children = match syntax {
                Some(TypeShape::Applied { args, .. } | TypeShape::Collection { args, .. }) => {
                    args.as_slice()
                }
                _ => &[],
            };
            let args = args
                .into_iter()
                .enumerate()
                .map(|(i, arg)| measured(arg, children.get(i)))
                .collect();
            let args = match head.as_ref() {
                TypeShape::Named {
                    binding: Binding::Imported { target },
                    ..
                } => match normalized(&text, target, args) {
                    Ok(ty) => return ty,
                    Err(args) => args,
                },
                _ => args,
            };
            TypeShape::Applied { text, head, args }
        }
        other => other,
    }
}

fn fact_shape(shape: &CompilerShape, index: &Index<'_>, definitions: &Definitions) -> TypeShape {
    match shape {
        CompilerShape::Applied { text, head, args } => TypeShape::Applied {
            text: text.clone(),
            head: Box::new(fact_shape(head, index, definitions)),
            args: args
                .iter()
                .map(|arg| fact_shape(arg, index, definitions))
                .collect(),
        },
        CompilerShape::Named { text, binding } => TypeShape::Named {
            text: text.clone(),
            binding: match binding {
                CompilerBinding::Source { module, at } => {
                    match declaration(definitions, index, module, at) {
                        Ok(Declaration {
                            id,
                            type_name: Some(target),
                        }) => Binding::Defined {
                            target: target.clone(),
                            definition_id: Some(id.clone()),
                        },
                        Err(cause) => Binding::Unproven { cause },
                        Ok(_) => Binding::Unproven {
                            cause: Unproven::MissingDefinition,
                        },
                    }
                }
                CompilerBinding::Builtin { target } => Binding::Builtin {
                    target: target.clone(),
                },
                CompilerBinding::Imported { target } => Binding::Imported {
                    target: target.clone(),
                },
                CompilerBinding::Unproven { cause } => Binding::Unproven { cause: *cause },
            },
        },
    }
}

fn mark_target_uses(index: &Index<'_>, sites: &mut [archkeel_facts::door::Site]) {
    for site in sites {
        if let (Some(SourceTarget::Bin | SourceTarget::BuildScript), Use::Entry { module, .. }) =
            (site.target_kind, &site.used)
        {
            site.other_crate = index.different_targets(&site.source, module);
        }
    }
}

/// The files that only another platform builds (AD-2406). The row of a `mod` line states it for the module tree
/// below the line. A file that a second line reaches needs a row for that line too. A macro or `include!` can
/// open a file without a written line, so a file that the compiler opened is never covered.
pub(crate) fn unopened(
    declared: &Declared,
    platform: &PlatformSites,
    opened: &BTreeSet<&str>,
) -> BTreeSet<String> {
    let row = |parent: &str, starts: &[(i64, i64)]| {
        (starts.iter()).any(|&(line, column)| {
            platform
                .excluded
                .contains(&(parent.to_owned(), line, column))
        })
    };
    let mut files = BTreeSet::new();
    loop {
        let covered = |lines: &[(String, Vec<(i64, i64)>)]| {
            (lines.iter()).all(|(parent, starts)| files.contains(parent) || row(parent, starts))
        };
        let more: Vec<_> = (declared.iter())
            .filter(|(file, _)| !files.contains(*file) && !opened.contains(file.as_str()))
            .filter(|(_, lines)| covered(lines))
            .map(|(file, _)| file.clone())
            .collect();
        if more.is_empty() {
            return files;
        }
        files.extend(more);
    }
}

fn dirname(path: &str) -> &str {
    std::path::Path::new(path)
        .parent()
        .and_then(std::path::Path::to_str)
        .unwrap_or_default()
}

fn within(path: &str, directory: &str) -> bool {
    directory.is_empty() || path.starts_with(&format!("{directory}/"))
}
