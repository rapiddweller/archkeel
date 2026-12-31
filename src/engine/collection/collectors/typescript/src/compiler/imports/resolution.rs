// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Project compiler resolution into local, installed and runtime evidence.

use std::path::Path;

use tsrs_ast::{Node, SourceFile};
use tsrs_compiler::Program;
use tsrs_core::{ModuleResolutionKind, P, ResolutionMode, Tristate, node_core_modules, tspath};
use tsrs_module::{
    DefaultResolver, ResolutionHost, ResolvedModule, ResolvedTypeReferenceDirective,
    ResolverOptions, mangle_scoped_package_name,
};
use tsrs_vfs::FS;

use crate::compiler::inputs::{ROOT, Result, relative};
use crate::compiler::location::{Gap, Place};
use crate::compiler::project::Project;

use super::written::Reference;
use crate::imports::{Form, Resolution as Target};

pub(super) struct Host<F: FS>(pub F);

impl<F: FS> ResolutionHost for Host<F> {
    fn fs(&self) -> &dyn FS {
        &self.0
    }

    fn get_current_directory(&self) -> &str {
        ROOT
    }
}

pub(super) fn fallback<'a>(program: &Program, host: &'a Host<impl FS>) -> DefaultResolver<'a> {
    tsrs_module::new_resolver(ResolverOptions::new(host, program.options()))
}

pub(super) fn implementation_resolver<'a>(
    program: &Program,
    host: &'a Host<impl FS>,
) -> DefaultResolver<'a> {
    // The compiler can resolve the implementation conditions without a declaration target.
    let mut options = program.options().get().clone();
    options.no_dts_resolution = Tristate::True;
    tsrs_module::new_resolver(ResolverOptions::new(host, P::new(options)))
}

pub(super) fn workspace_target(project: &Project<'_>, file: &str) -> Option<String> {
    let actual = project.inputs.realpath(file);
    if !actual.is_empty() && !installed(&actual) {
        return Some(relative(&actual).to_owned());
    }
    (!installed(file)).then(|| relative(file).to_owned())
}

pub(super) fn resolve(
    program: &Program,
    resolver: &DefaultResolver<'_>,
    source: P<SourceFile>,
    reference: &Reference,
) -> Result<Option<P<ResolvedModule>>> {
    let Some(literal) = reference.literal else {
        return Ok(None);
    };
    let observed = program.get_resolved_module_from_module_specifier(source, literal);
    if observed.is_some() || reference.form != Form::Require {
        return Ok(observed);
    }
    if !program.get_resolved_project_references().is_empty() {
        return Ok(None);
    }
    // The compiler does not collect every bare require.
    let (resolved, _) = resolver.resolve_module_name(
        literal.text(),
        source.file_name(),
        ResolutionMode::COMMON_JS,
        None,
    )?;
    Ok(Some(resolved))
}

pub(super) fn in_project(root: &str, file: &str) -> bool {
    file.strip_prefix(root)
        .is_some_and(|tail| tail.starts_with('/') && tail.len() > 1)
}

pub(super) use crate::compiler::inputs::installed;

fn installed_package(is_external: bool, pkg: &str, original: &str, file: &str) -> Option<String> {
    if !is_external {
        return None;
    }
    if !pkg.is_empty() {
        return Some(pkg.to_owned());
    }
    let root = tsrs_module::node_module_package_root_for_file(if original.is_empty() {
        file
    } else {
        original
    });
    root.rsplit_once("/node_modules/")
        .map(|(_, package)| package.trim_end_matches('/').to_owned())
        .filter(|package| !package.is_empty())
}

pub(super) fn directive_package(
    program: &Program,
    resolved: &ResolvedTypeReferenceDirective,
    specifier: &str,
) -> Option<String> {
    if resolved.is_external_library_import
        && resolved.primary
        && resolved.package_id.name.is_empty()
        && let Some(package) = primary_directive_manifest_name(program, resolved, specifier)
    {
        return Some(package);
    }
    installed_package(
        resolved.is_external_library_import,
        resolved.package_id.name,
        resolved.original_path,
        resolved.resolved_file_name,
    )
}

fn primary_directive_manifest_name(
    program: &Program,
    resolved: &ResolvedTypeReferenceDirective,
    specifier: &str,
) -> Option<String> {
    let roots = program.options().get().type_roots.as_ref()?;
    let file = if resolved.original_path.is_empty() {
        resolved.resolved_file_name
    } else {
        resolved.original_path
    };
    // A primary directory lookup can omit the package ID. Use the matched
    // candidate's manifest rather than the enclosing node_modules directory name.
    for root in roots {
        let root = root.trim_end_matches('/');
        let name = if root.ends_with("/node_modules/@types") {
            mangle_scoped_package_name(specifier)
        } else {
            specifier.to_owned()
        };
        let candidate = tspath::resolve_path(root, &[&name]);
        if !in_project(&candidate, file) {
            continue;
        }
        let manifest = tspath::combine_paths(&candidate, &["package.json"]);
        let package = program
            .get_package_json_info(&manifest)
            .and_then(|info| info.contents);
        if let Some(name) = package.and_then(|pkg| pkg.get().name.get_value())
            && !name.is_empty()
        {
            return Some(name.to_string());
        }
    }
    None
}

/// The written names of the built-in module of `specifier`, the canonical name first; empty when
/// the compiler lists no such module. `node:events` and `events` are one module. The prefix stays
/// in the name of a module that has no other form: `test` is not `node:test`.
pub(super) fn builtin_names(specifier: &str) -> Vec<String> {
    const PREFIX: &str = "node:";
    let known = node_core_modules();
    if !known.contains(specifier) {
        return Vec::new();
    }
    let bare = specifier.strip_prefix(PREFIX).unwrap_or(specifier);
    let mut names = vec![bare.to_owned(), format!("{PREFIX}{bare}")];
    names.retain(|name| known.contains(name));
    names
}

pub(super) struct WrittenTarget<'a> {
    pub source: P<SourceFile>,
    pub reference: &'a Reference,
    pub site: &'a Place,
    pub type_only: bool,
}

impl WrittenTarget<'_> {
    pub(super) fn target(
        &self,
        project: &Project<'_>,
        resolver: &DefaultResolver<'_>,
        implementation: &DefaultResolver<'_>,
        resolved: Option<P<ResolvedModule>>,
        gaps: &mut Vec<Gap>,
    ) -> Result<Target> {
        let Some(literal) = self.reference.literal else {
            return Ok(Target::Unresolved {
                reason: format!("Computed {} cannot be resolved", self.reference.form.name()),
            });
        };
        let specifier = literal.text();
        let resolved = resolved.filter(|module| module.is_resolved());
        if let Some(name) = builtin_names(specifier).into_iter().next()
            && (resolved.is_none() || specifier.starts_with("node:"))
        {
            return Ok(Target::Builtin { name });
        }
        let Some(resolved) = resolved else {
            return Ok(self.asset(project, resolver, specifier).map_or_else(
                || self.unresolved_project_module(project, specifier, gaps),
                |package| Target::External { package },
            ));
        };
        let file = resolved.resolved_file_name;
        if !resolved.is_external_library_import && !installed(file) {
            if in_project(crate::compiler::inputs::ROOT, file) {
                return self.local(project, literal, resolved, gaps);
            }
            return Ok(self.unresolved_module(specifier, gaps));
        }
        let mut linked = workspace_target(project, file);
        let target = if linked.is_none()
            && !self.type_only
            && !self.source.is_declaration_file()
            && tspath::is_declaration_file_name(file)
        {
            let mode = if self.reference.form == Form::Require {
                ResolutionMode::COMMON_JS
            } else {
                project
                    .program
                    .get_mode_for_usage_location(self.source, literal)
            };
            let (runtime, _) = implementation.resolve_module_name(
                specifier,
                self.source.file_name(),
                mode,
                None,
            )?;
            if !runtime.is_resolved()
                || tspath::is_declaration_file_name(runtime.resolved_file_name)
            {
                return Ok(self.unresolved_module(specifier, gaps));
            }
            linked = workspace_target(project, runtime.resolved_file_name);
            runtime
        } else {
            resolved
        };
        if let Some(path) = linked {
            return Ok(self.unresolved(
                format!("Installed package links to workspace source: {path}"),
                gaps,
            ));
        }
        Ok(installed_package(
            target.is_external_library_import,
            target.package_id.name,
            target.original_path,
            target.resolved_file_name,
        )
        .map_or_else(
            || self.unresolved_module(specifier, gaps),
            |package| Target::External { package },
        ))
    }

    fn local(
        &self,
        project: &Project<'_>,
        literal: P<Node>,
        resolved: P<ResolvedModule>,
        gaps: &mut Vec<Gap>,
    ) -> Result<Target> {
        let file = relative(resolved.resolved_file_name);
        if project.excluded.contains(file) {
            return Ok(self.unresolved(
                format!("Production import targets excluded test source: {file}"),
                gaps,
            ));
        }
        let declaration = tspath::is_declaration_file_name(file);
        let issue = if self.type_only {
            None
        } else {
            self.runtime_issue(project, literal, resolved, declaration)?
        };
        let runtime_file = (!declaration && issue.is_none()).then(|| file.to_owned());
        if let Some(reason) = issue {
            self.gap(reason, gaps);
        }
        if !project.selected.contains(file) {
            self.gap(
                format!("Local dependency outside selected source scope: {file}"),
                gaps,
            );
        }
        Ok(Target::Local {
            file: file.to_owned(),
            runtime_file,
            declaration_file: declaration.then(|| file.to_owned()),
        })
    }

    fn runtime_issue(
        &self,
        project: &Project<'_>,
        literal: P<Node>,
        resolved: P<ResolvedModule>,
        declaration: bool,
    ) -> Result<Option<String>> {
        let specifier = literal.text();
        if declaration {
            return Ok(Some(format!(
                "Runtime implementation unavailable for declaration: {}",
                relative(resolved.resolved_file_name)
            )));
        }
        if !written_relative(specifier) {
            return Ok(
                (!project.bundler || !self.projected_path(project, literal, resolved)?)
                    .then(|| format!("Local alias runtime conditions are not proven: {specifier}")),
            );
        }
        let exact = self.path(specifier);
        if resolved.resolved_file_name != exact
            && extension_is(specifier, &["js", "cjs", "mjs", "jsx"])
            && project.inputs.file_exists(&exact)
        {
            return Ok(Some(format!(
                "Written runtime file differs from compiler target: {specifier}"
            )));
        }
        if self.reference.form == Form::Require {
            let direct = extension_is(specifier, &["js", "cjs", "mjs", "jsx", "json"]);
            if !direct {
                return Ok(Some(format!(
                    "CommonJS runtime target is not proven: {specifier}"
                )));
            }
            if resolved.resolved_file_name != exact {
                return Ok(Some(format!(
                    "CommonJS runtime file is unavailable: {specifier}"
                )));
            }
        }
        let metadata = tspath::combine_paths(&exact, &["package.json"]);
        Ok(project
            .inputs
            .file_exists(&metadata)
            .then(|| format!("Local directory runtime metadata is not proven: {specifier}")))
    }

    fn projected_path(
        &self,
        project: &Project<'_>,
        literal: P<Node>,
        resolved: P<ResolvedModule>,
    ) -> Result<bool> {
        let program = project.program;
        let original = program.options();
        let specifier = literal.text();
        if original.module_resolution != ModuleResolutionKind::BUNDLER
            || !path_alias(program, specifier)
        {
            return Ok(false);
        }
        // A matched path must still lead to this file with competing aliases disabled.
        let host = Host(tsrs_vfs::bundled::wrap_fs(project.inputs.clone()));
        let mut options = original.get().clone();
        options.paths_base_path = options.get_paths_base_path(host.get_current_directory());
        options.resolve_package_json_exports = Tristate::False;
        options.resolve_package_json_imports = Tristate::False;
        let resolver = tsrs_module::new_resolver(ResolverOptions::new(&host, P::new(options)));
        let mode = program.get_mode_for_usage_location(self.source, literal);
        let (paths_only, _) =
            resolver.resolve_module_name(specifier, self.source.file_name(), mode, None)?;
        Ok(paths_only.resolved_file_name == resolved.resolved_file_name)
    }

    fn asset(
        &self,
        project: &Project<'_>,
        resolver: &DefaultResolver<'_>,
        specifier: &str,
    ) -> Option<String> {
        if self.type_only
            || !extension_is(
                specifier,
                &["css", "scss", "svg", "png", "jpg", "gif", "woff", "woff2"],
            )
        {
            return None;
        }
        if written_relative(specifier) {
            let path = self.path(specifier);
            return (in_project(ROOT, &path) && project.inputs.file_exists(&path))
                .then(|| "bundler:asset".to_owned());
        }
        if !project.bundler
            || self.reference.form != Form::Import
            || !self.reference.bindings.is_empty()
            || self.reference.attributes().is_some()
        {
            return None;
        }
        super::assets::package(project, resolver, self.source.file_name(), specifier)
    }

    fn path(&self, specifier: &str) -> String {
        tspath::resolve_path(
            &tspath::get_directory_path(self.source.file_name()),
            &[specifier],
        )
    }

    fn gap(&self, reason: impl Into<String>, gaps: &mut Vec<Gap>) {
        gaps.push(Gap::resolution(reason, Some(self.site.clone())));
    }

    fn unresolved(&self, reason: String, gaps: &mut Vec<Gap>) -> Target {
        self.gap(reason.clone(), gaps);
        Target::Unresolved { reason }
    }

    /// The project itself names the target. The scan never looks for a file that Git does not
    /// list, so a missing and an ignored file give one text with both causes (#3013).
    fn unresolved_project_module(
        &self,
        project: &Project<'_>,
        specifier: &str,
        gaps: &mut Vec<Gap>,
    ) -> Target {
        let named = if written_relative(specifier) {
            relative(&self.path(specifier)).to_owned()
        } else if specifier.starts_with('#') {
            "the package.json that defines this name, or its target".to_owned()
        } else if path_alias(project.program, specifier) {
            "the target of this tsconfig path".to_owned()
        } else {
            return self.unresolved_module(specifier, gaps);
        };
        let reason = format!("Unresolved module: {specifier}");
        let mut gap = Gap::resolution(reason.clone(), Some(self.site.clone()));
        gap.detail = Some(format!(
            "The Git inventory does not list {named} (missing, or ignored by Git). \
             If Git ignores the file, track it with `git add -f`"
        ));
        gaps.push(gap);
        Target::Unresolved { reason }
    }

    fn unresolved_module(&self, specifier: &str, gaps: &mut Vec<Gap>) -> Target {
        self.unresolved(format!("Unresolved module: {specifier}"), gaps)
    }
}

/// Whether `paths` of the tsconfig maps the specifier.
fn path_alias(program: &Program, specifier: &str) -> bool {
    let options = program.options();
    let patterns = tsrs_module::try_parse_patterns(options.paths.as_deref());
    tsrs_module::match_pattern_or_exact(&patterns, specifier).is_valid()
}

fn written_relative(specifier: &str) -> bool {
    specifier.starts_with("./") || specifier.starts_with("../")
}

fn extension_is(specifier: &str, extensions: &[&str]) -> bool {
    Path::new(specifier)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|extension| extensions.contains(&extension))
}
