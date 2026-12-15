// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Find gaps in the compiler-observed closure of an installed package entry.

use std::collections::{HashMap, HashSet, VecDeque};

use tsrs_ast::{
    Node, SourceFile, SourceFileParseOptions, is_global_scope_augmentation, is_string_literal_like,
};
use tsrs_core::{P, tspath};
use tsrs_module::{DefaultResolver, ResolvedModule, Resolver};
use tsrs_vfs::FS;

use crate::compiler::inputs::{Result, relative};
use crate::compiler::location::{Gap, Place, site};
use crate::compiler::project::Project;

use super::loader;
use super::resolution::{builtin, implementation, installed, resolve};
use super::written::{LoaderBindings, Observation, Reference, references};
use crate::imports::Form;

const MAX_FILES: usize = 20_000;

/// Keep the selected imports that enter installed code until the whole closure is known.
#[derive(Default)]
pub(in crate::compiler) struct Installed {
    entries: Vec<Entry>,
}

struct Entry {
    file: File,
    at: Place,
    runtime: Option<RuntimeEntry>,
}

pub(super) struct RuntimeEntry {
    source: P<SourceFile>,
    literal: P<Node>,
    form: Form,
}

impl RuntimeEntry {
    pub(super) fn from_reference(
        file: File,
        source: P<SourceFile>,
        reference: &Reference,
        type_only: bool,
    ) -> Option<Self> {
        (!type_only && !source.is_declaration_file() && tspath::is_declaration_file_name(file))
            .then(|| {
                Some(Self {
                    source,
                    literal: reference.literal?,
                    form: reference.form,
                })
            })
            .flatten()
    }

    fn implementation(
        &self,
        project: &Project<'_>,
        resolver: &DefaultResolver<'_>,
    ) -> Result<Implementation> {
        let resolved = implementation(
            project.program,
            resolver,
            self.source,
            self.literal,
            self.form,
            false,
        )?;
        let mut next = Vec::new();
        let blocker = module_link(project, &mut next, Some(resolved), self.literal.text());
        Ok(Implementation {
            file: next.first().copied(),
            blocker,
        })
    }
}

#[derive(Default)]
struct Implementation {
    file: Option<File>,
    blocker: Option<String>,
}

pub(super) struct Resolvers<'a> {
    pub syntax: DefaultResolver<'a>,
    pub implementation: DefaultResolver<'a>,
}

#[derive(Default)]
struct Step {
    next: Vec<&'static str>,
    blocker: Option<String>,
}

type File = &'static str;

#[derive(Default)]
struct Closure {
    incoming: HashMap<File, Vec<File>>,
    blockers: HashMap<File, String>,
    blocked_order: Vec<File>,
}

impl Installed {
    pub(super) fn add(&mut self, file: File, at: &Place, runtime: Option<RuntimeEntry>) {
        self.entries.push(Entry {
            file,
            at: at.clone(),
            runtime,
        });
    }

    pub(super) fn finish(
        &mut self,
        project: &Project<'_>,
        resolvers: &Resolvers<'_>,
        gaps: &mut Vec<Gap>,
    ) -> Result<()> {
        let entries = std::mem::take(&mut self.entries);
        let alternates: Vec<_> = entries
            .iter()
            .map(|entry| {
                entry
                    .runtime
                    .as_ref()
                    .map(|runtime| runtime.implementation(project, &resolvers.implementation))
                    .transpose()
                    .map(Option::unwrap_or_default)
            })
            .collect::<Result<_>>()?;
        let roots = entries
            .iter()
            .zip(&alternates)
            .flat_map(|(entry, implementation)| {
                [Some(entry.file), implementation.file]
                    .into_iter()
                    .flatten()
            });
        let closure = Closure::walk(roots, MAX_FILES, |file| {
            if project.context.is_canceled() {
                return Err("timeout".into());
            }
            step(project, resolvers, file)
        })?;
        let witnesses = closure.as_ref().map(Closure::witnesses);
        for (entry, alternate) in entries.into_iter().zip(alternates) {
            let blocker = match (&closure, &witnesses) {
                (Some(closure), Some(witnesses)) => {
                    closure.entry_reason(entry.file, alternate, witnesses)
                }
                _ => Some((format!(": more than {MAX_FILES} installed files"), None)),
            };
            let Some((reason, detail)) = blocker else {
                continue;
            };
            let mut gap = Gap::resolution(
                format!(
                    "Installed package can reach project source: {}{reason}",
                    relative(entry.file)
                ),
                Some(entry.at),
            );
            gap.detail = detail;
            gaps.push(gap);
        }
        Ok(())
    }
}

impl Closure {
    fn walk(
        entries: impl Iterator<Item = File>,
        max_files: usize,
        mut step: impl FnMut(File) -> Result<Step>,
    ) -> Result<Option<Self>> {
        let mut closure = Self::default();
        let mut pending = VecDeque::new();
        let mut seen = HashSet::new();
        for entry in entries {
            if seen.insert(entry) {
                pending.push_back(entry);
            }
        }
        while let Some(file) = pending.pop_front() {
            if seen.len() > max_files {
                return Ok(None);
            }
            let step = step(file)?;
            if let Some(reason) = step.blocker {
                closure.blockers.insert(file, reason);
                closure.blocked_order.push(file);
            }
            pending.extend(step.next.into_iter().filter(|&target| {
                closure.incoming.entry(target).or_default().push(file);
                seen.insert(target)
            }));
        }
        Ok(Some(closure))
    }

    fn witnesses(&self) -> HashMap<File, File> {
        let mut result: HashMap<_, _> = self
            .blocked_order
            .iter()
            .map(|&file| (file, file))
            .collect();
        let mut pending = VecDeque::from(self.blocked_order.clone());
        while let Some(file) = pending.pop_front() {
            let witness = result[file];
            for &from in self.incoming.get(file).into_iter().flatten() {
                match result.entry(from) {
                    std::collections::hash_map::Entry::Vacant(slot) => slot.insert(witness),
                    std::collections::hash_map::Entry::Occupied(_) => continue,
                };
                pending.push_back(from);
            }
        }
        result
    }

    fn entry_reason(
        &self,
        entry: File,
        alternate: Implementation,
        witnesses: &HashMap<File, File>,
    ) -> Option<(String, Option<String>)> {
        for root in [Some(entry), alternate.file].into_iter().flatten() {
            let Some(&file) = witnesses.get(root) else {
                continue;
            };
            let reason = &self.blockers[file];
            let mut route = String::new();
            if root != entry {
                route.push_str(&format!(" via runtime entry {}", relative(root)));
            }
            if file != root {
                route.push_str(&format!(" through {}", relative(file)));
            }
            let detail = format!("{}: {reason}", relative(file));
            return Some((format!("{route}: {reason}"), Some(detail)));
        }
        alternate
            .blocker
            .map(|reason| (format!(": runtime entry: {reason}"), None))
    }
}

fn step(project: &Project<'_>, resolvers: &Resolvers<'_>, file: &'static str) -> Result<Step> {
    project.inputs.validate()?;
    let (source, detached) = open(project, file);
    let mut result = Step::default();
    result.blocker = match source {
        Some(source) => inspect(project, resolvers, source, detached, &mut result.next)?,
        None => project
            .inputs
            .take_detached_size_gap(file)
            .or_else(|| Some("not read by the compiler".to_owned())),
    };
    Ok(result)
}

fn open(project: &Project<'_>, file: &str) -> (Option<P<SourceFile>>, bool) {
    let program = project.program;
    if let Some(source) = program.get_source_file(file) {
        return (Some(source), false);
    }
    let source = (tspath::has_js_file_extension(file) || tspath::has_ts_file_extension(file))
        .then(|| {
            program.host().get_source_file(SourceFileParseOptions {
                file_name: file.to_owned(),
                path: tspath::Path::from(file),
                external_module_indicator_options: Default::default(),
            })
        })
        .flatten();
    (source, true)
}

fn inspect(
    project: &Project<'_>,
    resolvers: &Resolvers<'_>,
    source: P<SourceFile>,
    detached: bool,
    next: &mut Vec<&'static str>,
) -> Result<Option<String>> {
    let program = project.program;
    if !source.diagnostics().is_empty()
        || !detached
            && !program
                .get_syntactic_diagnostics(project.context, Some(source))
                .is_empty()
    {
        return Ok(Some("syntax prevents complete module evidence".to_owned()));
    }
    let mut loader = LoaderBindings::default();
    for observation in references(source) {
        let reference = match observation {
            Observation::Reference(reference) => reference,
            Observation::LoaderEscape(binding) if !source.is_declaration_file() => {
                let at = site(loader::escape_access(binding))?;
                return Ok(Some(format!(
                    "a CommonJS loader can escape a direct call at {}:{}:{} (`{}`)",
                    at.file, at.line, at.column, at.excerpt
                )));
            }
            Observation::LoaderEscape(_) => continue,
        };
        let Some(literal) = reference
            .literal
            .filter(|literal| !literal.text().is_empty())
        else {
            let form = reference.form.name();
            let reason = if !source.is_declaration_file() && reference.form.runtime_call() {
                format!("a loader with an unknown target (computed {form})")
            } else {
                format!("unresolved module specifier ({form})")
            };
            return Ok(Some(reason));
        };
        let specifier = literal.text();
        let resolution = resolve(program, &resolvers.syntax, source, &reference, detached)?;
        if builtin(specifier)
            && (resolution.is_none_or(|module| !module.is_resolved())
                || !reference.type_only && specifier.starts_with("node:"))
        {
            loader.add(specifier, &reference);
            if reference.form == Form::Require
                && matches!(specifier, "node:module" | "module")
                && loader::could_create_loader(reference.node)
            {
                return Ok(Some(
                    "a loader with an unknown target (createRequire)".to_owned(),
                ));
            }
            continue;
        }
        if let Some(reason) = module_link(project, next, resolution, specifier) {
            return Ok(Some(reason));
        }
        if !reference.type_only
            && !source.is_declaration_file()
            && resolution
                .is_some_and(|module| tspath::is_declaration_file_name(module.resolved_file_name))
        {
            let resolved = implementation(
                program,
                &resolvers.implementation,
                source,
                literal,
                reference.form,
                detached,
            )?;
            if let Some(reason) = module_link(project, next, Some(resolved), specifier) {
                return Ok(Some(format!("runtime entry: {reason}")));
            }
        }
    }
    if !source.is_declaration_file() && loader.used(source) {
        return Ok(Some(
            "a loader with an unknown target (createRequire)".to_owned(),
        ));
    }
    directives(project, &resolvers.syntax, source, detached, next)
}

fn directives(
    project: &Project<'_>,
    resolver: &DefaultResolver<'_>,
    source: P<SourceFile>,
    detached: bool,
    next: &mut Vec<&'static str>,
) -> Result<Option<String>> {
    let program = project.program;
    for &reference in source.referenced_files() {
        let file = program
            .get_source_file_from_reference(source, reference)
            .map(|p| p.get().file_name());
        if let Some(reason) = link(project, next, file, &reference.file_name) {
            return Ok(Some(reason));
        }
    }
    for &reference in source.type_reference_directives() {
        let resolved = if detached {
            Some(
                resolver
                    .resolve_type_reference_directive(
                        &reference.file_name,
                        source.file_name(),
                        reference.resolution_mode,
                        None,
                    )
                    .0,
            )
        } else {
            program.get_resolved_type_reference_directive_from_type_reference_directive(
                reference, source,
            )
        };
        let file = resolved
            .filter(|resolution| resolution.is_resolved())
            .map(|resolution| resolution.resolved_file_name);
        if let Some(reason) = link(project, next, file, &reference.file_name) {
            return Ok(Some(reason));
        }
    }
    for &literal in source.module_augmentations() {
        if !is_string_literal_like(literal)
            || literal.parent().is_some_and(is_global_scope_augmentation)
        {
            continue;
        }
        let augmentation = Reference::new(Form::Import, literal, Some(literal), true);
        let resolved = resolve(program, resolver, source, &augmentation, detached)?
            .filter(|module| module.is_resolved());
        if resolved.is_none() && builtin(literal.text()) {
            continue;
        }
        if let Some(reason) = link(
            project,
            next,
            resolved.map(|module| module.resolved_file_name),
            literal.text(),
        ) {
            return Ok(Some(reason));
        }
    }
    Ok(None)
}

fn module_link(
    project: &Project<'_>,
    next: &mut Vec<&'static str>,
    resolved: Option<P<ResolvedModule>>,
    specifier: &str,
) -> Option<String> {
    if resolved
        .is_some_and(|module| !module.is_resolved() && module.resolution_diagnostics.is_empty())
    {
        // A completed lookup with no file adds no edge (AD-798).
        return None;
    }
    let file = resolved
        .filter(|module| module.is_resolved())
        .map(|module| module.resolved_file_name);
    link(project, next, file, specifier)
}

fn link(
    project: &Project<'_>,
    next: &mut Vec<&'static str>,
    file: Option<&'static str>,
    specifier: &str,
) -> Option<String> {
    let Some(file) = file else {
        return Some(format!("unresolved module {specifier}"));
    };
    let actual = project.inputs.realpath(file);
    if !installed(file) || !actual.is_empty() && !installed(&actual) {
        return Some(relative(if actual.is_empty() { file } else { &actual }).to_owned());
    }
    next.push(file);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_file_limit_is_shared_across_roots_and_cycles() {
        let mut visited = Vec::new();
        let mut step = |file: File| {
            visited.push(file);
            Ok(Step {
                next: vec![if file == "shared" { "a" } else { "shared" }],
                blocker: None,
            })
        };
        let roots = ["a", "b", "a"];
        assert!(
            Closure::walk(roots.into_iter(), 2, &mut step)
                .unwrap()
                .is_none()
        );
        assert!(
            Closure::walk(roots.into_iter(), 3, &mut step)
                .unwrap()
                .is_some()
        );
        assert_eq!(visited, ["a", "a", "b", "shared"]);
    }
}
