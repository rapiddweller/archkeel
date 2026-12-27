// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::door::{SourceTarget, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::type_shape::{Binding, TypeShape, Unproven};

use crate::builder::{Builder, PlatformSites};
use crate::modules::Index;
use crate::scan::signature::{normalized, unknown};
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
        definitions: &Definitions,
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
                    definitions,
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
}

type Observation = (CompilerShape, Option<u8>);

pub(crate) struct SignatureTypes<'a> {
    positions: BTreeMap<(String, TypeLocation), Option<Observation>>,
    index: &'a Index<'a>,
    definitions: &'a Definitions,
}

impl Builder {
    pub(crate) fn signature_types<'a>(
        &mut self,
        index: &'a Index<'a>,
        definitions: &'a Definitions,
    ) -> SignatureTypes<'a> {
        let mut positions: BTreeMap<_, Option<Observation>> = BTreeMap::new();
        let configurations = self.type_reach.iter_mut().flat_map(|facts| {
            std::iter::once(&mut facts.written).chain(&mut facts.analysis_written)
        });
        for receipt in configurations.flat_map(|facts| std::mem::take(&mut facts.signature_types)) {
            let Some(module) = index.compiler_owner(&receipt.module, &receipt.at.0) else {
                continue;
            };
            let observation = (receipt.shape, receipt.error_index);
            positions
                .entry((module, receipt.at))
                .and_modify(|old| *old = old.take().filter(|known| known == &observation))
                .or_insert(Some(observation));
        }
        SignatureTypes {
            positions,
            index,
            definitions,
        }
    }
}

impl SignatureTypes<'_> {
    pub(crate) fn variant(&self, module: &Module, syntax: &TypeShape, sites: &[Site]) -> TypeShape {
        let mut payload = syntax.clone();
        if let TypeShape::Collection { args, .. } = &mut payload {
            for (field, site) in args.iter_mut().zip(sites) {
                let ty = match field {
                    TypeShape::Annotated { inner, .. } => inner.as_mut(),
                    ty => ty,
                };
                *ty = self.at(module, site, ty).0;
            }
        }
        payload
    }

    pub(crate) fn at(
        &self,
        module: &Module,
        site: &Site,
        syntax: &TypeShape,
    ) -> (TypeShape, Option<u8>) {
        let key = (
            module.module.clone(),
            (module.rel.clone(), site.line, site.column),
        );
        match self.positions.get(&key) {
            Some(Some((shape, error))) if shape.text() == syntax.text() => {
                (fact_shape(shape, self.index, self.definitions), *error)
            }
            Some(_) => (unknown(syntax.text().into(), Unproven::NotSole), None),
            None => {
                let mut shape = syntax.clone();
                crate::scan::signature::written(&mut shape, &module.scan);
                (shape, None)
            }
        }
    }
}

impl CompilerShape {
    fn text(&self) -> &str {
        match self {
            Self::Applied { text, .. } => text,
            Self::Named(name) => &name.text,
        }
    }
}

fn fact_shape(shape: &CompilerShape, index: &Index<'_>, definitions: &Definitions) -> TypeShape {
    let named = |text: &str, binding| TypeShape::Named {
        text: text.into(),
        binding: fact_binding(binding, index, definitions),
    };
    match shape {
        CompilerShape::Named(name) => match &name.binding {
            CompilerBinding::Builtin { target } => normalized(&name.text, target, Vec::new())
                .unwrap_or_else(|_| named(&name.text, &name.binding)),
            _ => named(&name.text, &name.binding),
        },
        CompilerShape::Applied { text, head, args } => {
            let args = args
                .iter()
                .map(|arg| fact_shape(arg, index, definitions))
                .collect();
            let args = match &head.binding {
                CompilerBinding::Builtin { target } => match normalized(text, target, args) {
                    Ok(ty) => return ty,
                    Err(args) => args,
                },
                _ => args,
            };
            TypeShape::Applied {
                text: text.clone(),
                head: Box::new(named(&head.text, &head.binding)),
                args,
            }
        }
    }
}

fn fact_binding(
    binding: &CompilerBinding,
    index: &Index<'_>,
    definitions: &Definitions,
) -> Binding {
    match binding {
        CompilerBinding::Source { module, at } => match declaration(definitions, index, module, at)
        {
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
        },
        CompilerBinding::Builtin { target } => Binding::Builtin {
            target: target.clone(),
        },
        CompilerBinding::Imported { target } => Binding::Imported {
            target: target.clone(),
        },
        CompilerBinding::Unproven { cause } => Binding::Unproven { cause: *cause },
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
