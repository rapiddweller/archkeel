// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Load the measured project and let the compiler select and resolve its inputs.

use super::inputs::{
    Inputs, Mode, ROOT, Request, Result, Scope, installed as is_installed, relative,
};
use super::location::{Gap, diagnostic};
use archkeel_facts::envelope::CollectorFailure;
use archkeel_source::{
    paths::{join, within},
    work,
};
use std::collections::BTreeSet;
use std::sync::Arc;
use tsrs_ast::{Diagnostic, SourceFile, is_json_source_file};
use tsrs_compiler::{Context, Program, ProgramOptions, new_compiler_host, new_program};
use tsrs_core::{ModuleResolutionKind, P};
use tsrs_tsoptions::{
    ParseConfigHost, ParsedCommandLine, get_parsed_command_line_of_config_file,
    get_supported_extensions,
};
use tsrs_vfs::{FS, bundled};

pub(super) struct Project<'a> {
    pub(super) root: &'static str,
    pub(super) inputs: std::sync::Arc<Inputs>,
    pub(super) input_errors: Vec<String>,

    pub(super) context: &'a Context,
    pub(super) program: &'static Program,
    pub(super) files: Vec<P<SourceFile>>,
    pub(super) selected: BTreeSet<String>,
    pub(super) external_files: BTreeSet<String>,
    pub(super) excluded: BTreeSet<String>,
    pub(super) bundler: bool,
    pub(super) mode: Mode,
}

impl Project<'_> {
    pub(super) fn identity(&self, name: &str) -> String {
        let real = self.inputs.realpath(&format!("{ROOT}/{name}"));
        relative(&real).to_owned()
    }
    pub(super) fn page_text(&self, name: &str) -> Option<String> {
        String::from_utf8(self.inputs.bytes(name)?).ok()
    }
}

impl ParseConfigHost for Inputs {
    fn fs(&self) -> &dyn FS {
        self
    }
    fn get_current_directory(&self) -> &str {
        ROOT
    }
    fn is_content_mapper_package_allowed(&self, _: &str) -> bool {
        false
    }
}

pub(in crate::compiler) fn in_project(file: &str) -> bool {
    file.starts_with("/work/") && !is_installed(file)
}

impl Scope {
    fn contains(&self, file: &str) -> bool {
        file.starts_with("/work/") && self.roots.iter().any(|root| within(root, relative(file)))
    }
    fn selected(&self, file: &str) -> bool {
        self.contains(file) && in_project(file) && !self.excluded.contains(relative(file))
    }
}

pub(super) fn depth(source: P<SourceFile>, limit: usize) -> Result<()> {
    let mut nodes = vec![(source.as_node(), 0)];
    while let Some((node, level)) = nodes.pop() {
        if level > limit {
            work::refuse_depth(relative(source.file_name()));
            return Err("compiler syntax exceeds depth limit".into());
        }
        node.for_each_child(&mut |child| {
            nodes.push((child, level + 1));
            false
        });
    }
    Ok(())
}

fn errors(
    errors: Vec<P<Diagnostic>>,
    tests: bool,
    mut program_gaps: Option<&mut Vec<Gap>>,
    mode: Mode,
) -> Result<()> {
    let mut refused = Vec::new();
    for d in errors {
        if d.category() != tsrs_diagnostics::Category::Error {
            continue;
        }
        match d.code() {
            18002 | 18003 if tests => {}
            5023 | 5108 if mode == Mode::Discovery && program_gaps.is_some() => {
                if let Some(gaps) = &mut program_gaps {
                    gaps.push(Gap::tolerated(d));
                }
            }
            2688 | 6053 | 6059 => match &mut program_gaps {
                Some(gaps) => gaps.push(Gap::tolerated(d)),
                None => refused.push(diagnostic(d)),
            },
            // An `extends` file: its options decide each resolution, so there is no partial result.
            5083 => refused.push(format!(
                "{} The Git inventory does not list it (missing, or ignored by Git). If Git ignores it, track it with `git add -f`",
                diagnostic(d)
            )),
            _ => refused.push(diagnostic(d)),
        }
    }
    if !refused.is_empty() {
        return Err(CollectorFailure::Project(refused.join("\n")).into());
    }
    Ok(())
}

pub(super) fn compile<'a>(
    context: &'a Context,
    request: &Request,
    gaps: &mut Vec<Gap>,
) -> Result<(Project<'a>, BTreeSet<String>)> {
    let input = Arc::new(Inputs::new(request)?);
    let scope = &request.scope;
    let mut installed = BTreeSet::new();
    let line = configure(request, &input, gaps, &mut installed)?;
    // Charge just the configured roots before parsing. The compiler host will
    // read the same captured bytes. Imports remain demand-driven.
    for file in line.file_names() {
        if input.bytes(relative(file)).is_none() {
            input.validate()?;
        }
    }
    let host = new_compiler_host(
        ROOT,
        Arc::new(bundled::wrap_fs(input.clone())),
        &bundled::lib_path(),
        None,
        None,
        None,
    );
    let mut options = ProgramOptions::new(P::new(line), host);
    // SourceTree budgets belong to the reading thread.
    options.single_threaded = tsrs_core::Tristate::True;
    let program = new_program(context, options).map_err(|e| e.to_string())?;
    let diagnostics = program.get_options_diagnostics();
    input.validate()?;
    let first = gaps.len();
    errors(diagnostics, false, Some(gaps), request.mode)?;
    let input_errors = gaps[first..].iter().map(|g| g.reason.clone()).collect();
    for file in program.command_line().file_names() {
        if program.get_source_file(file).is_none() {
            return Err(format!("input_not_read: {}", relative(file)).into());
        }
    }
    let mut files = Vec::new();
    let mut selected = BTreeSet::new();
    let mut external_files = BTreeSet::new();
    let limit = work::depth_limit().ok_or("missing compiler work budget")?;
    for &source in program.source_files() {
        let file = source.file_name();
        if !scope.contains(file) {
            continue;
        }
        if is_installed(file) {
            let package = tsrs_module::node_module_package_root_for_file(file);
            let manifest = format!("{}/package.json", package.trim_end_matches('/'));
            if program.is_source_file_from_external_library(source)
                && program
                    .get_package_json_info(&manifest)
                    .and_then(|entry| entry.contents)
                    .is_some_and(|pkg| pkg.parseable && !pkg.name.value.is_empty())
            {
                external_files.insert(relative(file).to_owned());
            } else {
                installed.insert(relative(file).to_owned());
            }
            continue;
        }
        if !scope.selected(file)
            || program.is_source_file_default_library(source.path())
            || is_json_source_file(source)
        {
            continue;
        }
        depth(source, limit)?;
        files.push(source);
        selected.insert(relative(file).to_owned());
    }
    if files.is_empty() {
        return Err("no configured TypeScript files".into());
    }
    files.sort_by(|a, b| a.file_name().cmp(b.file_name()));
    let bundler =
        scope.bundler && program.options().module_resolution == ModuleResolutionKind::BUNDLER;
    if scope.bundler && !bundler {
        gaps.push(Gap::resolution(
            "Bundler mode requires moduleResolution bundler",
            None,
        ))
    }
    Ok((
        Project {
            program,
            context,
            files,
            selected,
            external_files,
            mode: request.mode,
            excluded: scope.excluded.clone(),
            bundler,
            root: ROOT,
            input_errors,
            inputs: input,
        },
        installed,
    ))
}

fn configure(
    request: &Request,
    input: &Inputs,
    gaps: &mut Vec<Gap>,
    installed: &mut BTreeSet<String>,
) -> Result<ParsedCommandLine> {
    let scope = &request.scope;
    let config = join(ROOT, &request.config);
    if !input.file_exists(&config) {
        return Err("unavailable tsconfig".into());
    }
    let (line, failures) = get_parsed_command_line_of_config_file(&config, None, None, input, None);
    errors(failures, false, None, request.mode)?;
    input.validate()?;
    let line = line.ok_or("cannot parse tsconfig")?;
    let extensions = get_supported_extensions(line.compiler_options().as_deref(), &[]);
    // Declaration merging depends on the order in tsconfig.
    let mut roots: Vec<_> = line
        .file_names()
        .iter()
        .filter(|file| scope.selected(file))
        .cloned()
        .collect();
    installed.extend(
        line.file_names()
            .iter()
            .filter(|file| scope.contains(file) && is_installed(file))
            .map(|file| relative(file).to_owned()),
    );
    let configured: BTreeSet<_> = roots.iter().map(String::as_str).collect();
    let mut added = BTreeSet::new();
    let mut tests = false;
    for test in &scope.tests {
        if !extensions.iter().flatten().any(|ext| test.ends_with(ext)) {
            continue;
        }
        let file = join(ROOT, test);
        if !scope.selected(&file) || relative(&file) != test || !input.file_exists(&file) {
            return Err(format!("unavailable test: {test}").into());
        }
        if !configured.contains(file.as_str()) {
            added.insert(file);
        }
        tests = true;
    }
    roots.extend(added);
    errors(
        line.get_config_file_parsing_diagnostics(),
        tests,
        (request.mode == Mode::Discovery).then_some(gaps),
        request.mode,
    )?;
    if roots.is_empty() {
        return Err(CollectorFailure::Project(
            if scope.excluded.is_empty() {
                "No TypeScript inputs under the scan roots"
            } else {
                "No production source files in scope after the test exclusion"
            }
            .to_owned(),
        )
        .into());
    }
    if !line.project_references().is_empty() {
        gaps.push(Gap::collection(
            "Project references require separately observed projects",
            None,
        ))
    }
    let mut line = line.with_file_names(roots);
    let mut options = (*line.compiler_options().ok_or("missing compiler options")?).clone();
    options.no_emit = tsrs_core::Tristate::True;
    line.parsed_config.compiler_options = Some(P::new(options));
    Ok(line)
}
