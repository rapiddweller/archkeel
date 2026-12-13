// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect native TypeScript dependency facts in the compiler reply protocol.

mod installed;
mod loader;
mod resolution;
mod routes;
#[cfg(test)]
mod tests;
mod written;

pub(crate) use installed::Installed;

use serde::Serialize;
use tsrs_ast::{Node, SourceFile, get_source_file_of_node};
use tsrs_checker::Checker;
use tsrs_core::{ModuleKind, P, tspath};
use tsrs_module::DefaultResolver;

use crate::{Gap, Place, Project, ROOT, Result, relative, runtime, site, site_range};

use self::installed::{Resolvers, RuntimeEntry};
use self::resolution::{Host, WrittenTarget, in_project, installed_package};
use self::routes::{Route, Routes};
use self::written::{Observation, Reference};

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Form {
    Import,
    Reexport,
    ImportEquals,
    DynamicImport,
    ImportType,
    Require,
}

impl Form {
    fn name(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Reexport => "reexport",
            Self::ImportEquals => "import_equals",
            Self::DynamicImport => "dynamic_import",
            Self::ImportType => "import_type",
            Self::Require => "require",
        }
    }

    fn runtime_call(self) -> bool {
        matches!(self, Self::DynamicImport | Self::Require)
    }
}

#[derive(Clone, Serialize)]
struct Hop {
    file: String,
    symbol: String,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Target {
    Local {
        file: String,
        runtime_file: Option<String>,
        declaration_file: Option<String>,
    },
    External {
        package: String,
    },
    Builtin {
        name: String,
    },
    Unresolved {
        reason: String,
    },
}

#[derive(Serialize)]
pub(crate) struct Import {
    form: Form,
    site: Place,
    specifier: Option<String>,
    type_only: bool,
    module_level: bool,
    fixed_runtime_load: bool,
    target: Target,
    symbol: Option<String>,
    binding: Option<String>,
    symbols_known: bool,
    reexport_chain: Option<Vec<Hop>>,
    route_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    operation: Option<runtime::Operation>,
}

struct Rows<'a, 'p> {
    project: &'a Project<'p>,
    source: P<SourceFile>,
    items: Vec<Import>,
    routes: Routes<'a, 'p>,
    gaps: &'a mut Vec<Gap>,
}

impl Rows<'_, '_> {
    fn write(
        &mut self,
        checker: &mut Checker,
        resolver: &DefaultResolver<'_>,
        reference: Reference,
    ) -> Result<()> {
        let source = self.source;
        let form = reference.form;
        let at = excerpt(site(reference.node)?);
        if form == Form::Require
            && !loader::root(reference.node.as_call_expression().expression())
                .is_some_and(|binding| self.real_require(checker, binding))
        {
            self.gaps.push(Gap::resolution(
                "Unproven or shadowed require call",
                Some(at),
            ));
            return Ok(());
        }
        let specifier = reference.literal.map(|literal| literal.text().to_owned());
        if specifier.is_none() && !form.runtime_call() {
            self.gaps.push(Gap::resolution(
                format!("Missing module specifier: {}", form.name()),
                Some(at.clone()),
            ));
        }
        let verbatim = reference.inline_types
            && self
                .project
                .program
                .options()
                .verbatim_module_syntax
                .is_true()
            && !source.is_declaration_file();
        let target_evidence = WrittenTarget {
            source,
            reference: &reference,
            site: &at,
            type_only: reference.type_only && !verbatim,
        };
        let resolved =
            resolution::resolve(self.project.program, resolver, source, &reference, false)?;
        let (target, installed) = target_evidence.target(self.project, resolved, self.gaps)?;
        if let Some(file) = installed {
            let runtime =
                RuntimeEntry::from_reference(file, source, &reference, target_evidence.type_only);
            self.project.installed.borrow_mut().add(file, &at, runtime);
        }
        let target_source = match target {
            Target::Local { .. } => {
                resolved.and_then(|m| self.project.program.get_source_file(m.resolved_file_name))
            }
            _ => None,
        };
        let module_level = !form.runtime_call()
            && form != Form::ImportType
            && reference.node.parent() == Some(source.as_node());
        let fixed_runtime_load = form == Form::Require
            && specifier
                .as_ref()
                .is_some_and(|specifier| !specifier.is_empty())
            && !source.is_declaration_file();
        let operation = (form.runtime_call() && specifier.is_none())
            .then(|| runtime::operation(reference.node))
            .transpose()?;
        let base = Import {
            form,
            site: at,
            specifier,
            type_only: reference.type_only && !verbatim,
            module_level,
            fixed_runtime_load,
            target,
            symbol: None,
            binding: None,
            symbols_known: false,
            reexport_chain: None,
            route_complete: None,
            operation,
        };
        let bindings = reference.bindings;
        for binding in &bindings {
            self.binding(checker, target_source, &base, binding);
        }
        if bindings.is_empty() || verbatim {
            let symbols_known = self.static_object(&base, target_source);
            self.items.push(Import {
                symbols_known,
                ..base
            });
        }
        Ok(())
    }

    fn static_object(&self, base: &Import, target_source: Option<P<SourceFile>>) -> bool {
        let Target::Local {
            ref file,
            runtime_file: Some(_),
            ..
        } = base.target
        else {
            return false;
        };
        matches!(base.form, Form::Import | Form::ImportEquals)
            && base.module_level
            && !base.type_only
            && !self.syntax_errors(self.source)
            && target_source.is_some_and(|target| !self.syntax_errors(target))
            && self.project.selected.contains(file)
    }

    fn syntax_errors(&self, source: P<SourceFile>) -> bool {
        !self
            .project
            .program
            .get_syntactic_diagnostics(self.project.context, Some(source))
            .is_empty()
    }

    fn binding(
        &mut self,
        checker: &mut Checker,
        target: Option<P<SourceFile>>,
        base: &Import,
        binding: &written::Binding,
    ) {
        let runtime_target = matches!(
            base.target,
            Target::Local {
                runtime_file: Some(_),
                ..
            }
        );
        let source = target.filter(|&target| {
            (binding.type_only || runtime_target) && self.routes.usable(checker, target)
        });
        let define = |name: Option<&str>, known: bool, hops, complete| Import {
            form: base.form,
            site: base.site.clone(),
            specifier: base.specifier.clone(),
            type_only: binding.type_only,
            module_level: base.module_level,
            fixed_runtime_load: base.fixed_runtime_load,
            target: base.target.clone(),
            symbol: name.map(str::to_owned),
            binding: Some(binding.name.to_owned()),
            symbols_known: known,
            reexport_chain: Some(hops),
            route_complete: complete,
            operation: None,
        };
        let Some(source) = source else {
            self.items
                .push(define(binding.symbol, false, Vec::new(), None));
            return;
        };
        if let Some(name) = binding.symbol {
            let Route { hops, complete } = self.routes.proven(checker, source, name);
            if hops.is_empty() {
                let specifier = base.specifier.as_deref().unwrap_or_default();
                self.gaps.push(Gap::resolution(
                    format!("Unresolved export: {specifier}:{name}"),
                    Some(base.site.clone()),
                ));
            }
            self.items
                .push(define(Some(name), !hops.is_empty(), hops, Some(complete)));
            return;
        }
        let Some(mut names) = self.routes.names(checker, source) else {
            self.items
                .push(define(None, false, Vec::new(), Some(false)));
            return;
        };
        if base.form == Form::Reexport && binding.name == "*" {
            names.retain(|name| *name != "default");
        }
        if names.is_empty() {
            self.items.push(define(None, false, Vec::new(), Some(true)));
        }
        for name in names {
            let Route { hops, complete } = self.routes.proven(checker, source, name);
            self.items
                .push(define(Some(name), true, hops, Some(complete)));
        }
    }

    fn real_require(&self, checker: &mut Checker, binding: P<Node>) -> bool {
        if self
            .project
            .program
            .get_emit_module_format_of_file(self.source)
            != ModuleKind::COMMON_JS
        {
            return false;
        }
        checker
            .get_symbol_at_location_exported(binding)
            .is_none_or(|symbol| {
                symbol.declarations().iter().all(|&declaration| {
                    get_source_file_of_node(declaration).is_some_and(|source| {
                        source.is_declaration_file()
                            && source.file_name().contains("/node_modules/@types/node/")
                    })
                })
            })
    }

    fn directives(&mut self) -> Result<()> {
        let program = self.project.program;
        let source = self.source;
        for &reference in source.type_reference_directives() {
            let at = excerpt(site_range(source, reference.pos(), reference.end())?);
            let found = program
                .get_resolved_type_reference_directive_from_type_reference_directive(
                    reference, source,
                )
                .filter(|resolved| tspath::is_declaration_file_name(resolved.resolved_file_name))
                .and_then(|resolved| {
                    Some((
                        resolved.resolved_file_name,
                        installed_package(
                            resolved.is_external_library_import,
                            resolved.package_id.name,
                            resolved.original_path,
                            resolved.resolved_file_name,
                        )?,
                    ))
                });
            if let Some((file, package)) = found {
                self.project.installed.borrow_mut().add(file, &at, None);
                self.directive(at, package.clone(), Target::External { package });
            } else {
                self.gaps.push(Gap::resolution(
                    format!(
                        "Unresolved triple-slash types reference: {}",
                        reference.file_name
                    ),
                    Some(at),
                ));
            }
        }
        for &reference in source.referenced_files() {
            let at = excerpt(site_range(source, reference.pos(), reference.end())?);
            let Some(target) = program
                .get_source_file_from_reference(source, reference)
                .filter(|&target| {
                    target != source
                        && in_project(ROOT, target.file_name())
                        && !program.is_source_file_from_external_library(target)
                })
            else {
                self.gaps.push(Gap::resolution(
                    format!("Unobserved triple-slash reference: {}", reference.file_name),
                    Some(at),
                ));
                continue;
            };
            let file = relative(target.file_name()).to_owned();
            if !self.project.selected.contains(&file) {
                self.gaps.push(Gap::resolution(
                    format!("Local dependency outside selected source scope: {file}"),
                    Some(at.clone()),
                ));
            }
            let declaration_file = target.is_declaration_file().then(|| file.clone());
            self.directive(
                at,
                reference.file_name.clone(),
                Target::Local {
                    file,
                    runtime_file: None,
                    declaration_file,
                },
            );
        }
        for &reference in source.lib_reference_directives() {
            let at = excerpt(site_range(source, reference.pos(), reference.end())?);
            self.gaps.push(Gap::resolution(
                format!("Unobserved triple-slash reference: {}", reference.file_name),
                Some(at),
            ));
        }
        Ok(())
    }

    fn directive(&mut self, site: Place, specifier: String, target: Target) {
        self.items.push(Import {
            form: Form::ImportType,
            site,
            specifier: Some(specifier),
            type_only: true,
            module_level: false,
            fixed_runtime_load: false,
            target,
            symbol: None,
            binding: None,
            symbols_known: false,
            reexport_chain: None,
            route_complete: None,
            operation: None,
        });
    }
}

fn excerpt(mut at: Place) -> Place {
    // The dependency record cites the first line while retaining the whole span.
    let excerpt = at
        .excerpt
        .split(['\r', '\n', '\u{2028}', '\u{2029}'])
        .next()
        .unwrap_or_default();
    at.excerpt = excerpt.trim().to_owned();
    at
}

/// Collect imports and gaps with the project compiler and its snapshot host.
pub(crate) fn collect(
    project: &Project<'_>,
    source: P<SourceFile>,
    gaps: &mut Vec<Gap>,
) -> Result<Vec<Import>> {
    let host = Host(project.program.host().as_ref());
    let resolver = resolution::fallback(project.program, &host);
    let mut rows = Rows {
        project,
        source,
        items: Vec::new(),
        routes: Routes::new(project),
        gaps,
    };
    rows.directives()?;
    let mut checker = project
        .program
        .get_type_checker_for_file_exclusive(project.context, source);
    for observation in written::references(source) {
        if project.context.is_canceled() {
            return Err("timeout".into());
        }
        match observation {
            Observation::Reference(reference) => rows.write(&mut checker, &resolver, reference)?,
            Observation::LoaderEscape(binding)
                if !source.is_declaration_file() && rows.real_require(&mut checker, binding) =>
            {
                rows.gaps.push(Gap::resolution(
                    "CommonJS loader can escape a direct call",
                    Some(excerpt(site(binding)?)),
                ))
            }
            Observation::LoaderEscape(_) => {}
        }
    }
    rows.items
        .sort_by_key(|row| (row.site.line, row.site.column, row.binding.is_some()));
    Ok(rows.items)
}

/// Check the installed closure once after collecting all project import sites.
pub(crate) fn finish(project: &Project<'_>, gaps: &mut Vec<Gap>) -> Result<()> {
    let host = Host(project.program.host().as_ref());
    let resolvers = Resolvers {
        syntax: resolution::fallback(project.program, &host),
        implementation: resolution::implementation_resolver(project.program, &host),
    };
    project
        .installed
        .borrow_mut()
        .finish(project, &resolvers, gaps)
}

/// Read written browser route candidates from the same compiler syntax visitor.
pub(crate) fn routes(source: P<SourceFile>) -> Result<Vec<(i64, Option<String>)>> {
    written::references(source)
        .into_iter()
        .filter_map(|observation| match observation {
            Observation::Reference(reference) if !reference.type_only => {
                let url = if matches!(reference.form, Form::Require | Form::ImportEquals) {
                    None
                } else {
                    reference.literal.map(|literal| literal.text().to_owned())
                };
                Some(site(reference.node).map(|site| (site.line, url)))
            }
            Observation::LoaderEscape(node) => Some(site(node).map(|site| (site.line, None))),
            Observation::Reference(_) => None,
        })
        .collect()
}
