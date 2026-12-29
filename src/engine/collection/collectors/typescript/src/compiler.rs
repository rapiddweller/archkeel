// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One compiler program per measured TypeScript project.

#[cfg(test)]
#[path = "../tests/unit/compiler/call_owners.rs"]
mod call_owners;
#[cfg(test)]
#[path = "../tests/unit/compiler/current.rs"]
mod current;
mod declarations;
mod imports;
mod inputs;
mod location;
pub(crate) use inputs::Measured as Input;
pub(crate) use location::{Gap as Problem, Kind as ProblemKind};
mod pages;
mod project;
mod runtime;
#[cfg(test)]
#[path = "../tests/unit/compiler/tests.rs"]
mod tests;

use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::request::TypeScriptRequest;
use archkeel_source::{ReadScope, work};
pub use inputs::Mode;
pub(super) use inputs::Scope;
use inputs::{Measured, Request, Result, relative};
use location::{Gap, diagnostic, site_range};
use serde::Serialize;
use std::collections::BTreeSet;
use std::time::Duration;
use tsrs_compiler::Context;
use tsrs_core::P;

#[derive(Serialize)]
pub(crate) struct Source {
    pub(crate) path: String,
    pub(crate) imports: Vec<crate::imports::Import>,
    pub(crate) runtime: runtime::Runtime,
}

#[derive(Serialize)]
pub(crate) struct Scan {
    pub(crate) files: Vec<Source>,
    pub(crate) installed_sources: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) external_files: BTreeSet<String>,
    pub(crate) gaps: Vec<Gap>,
    pub(crate) pages: crate::page_loads::Pages,
    pub(crate) bundler: bool,
}

/// One diagnostic of the project compiler, with its place when the compiler gives one.
#[derive(Serialize)]
struct Reported {
    code: String,
    message: String,
    at: Option<location::Place>,
}

#[derive(Serialize)]
struct Provider {
    typescript: &'static str,
    tsconfig: String,
    tsconfig_sha256: String,
    diagnostics: Vec<Reported>,
    configuration: Vec<Reported>,
}

#[derive(Serialize)]
pub(crate) struct Document {
    provider: Provider,
    #[serde(flatten)]
    facts: declarations::Declarations,
}

#[derive(Serialize)]
pub(crate) struct Output {
    pub(crate) scan: Scan,
    pub(crate) inputs: Vec<Measured>,
    pub(crate) declarations: Document,
}

/// Each diagnostic of the compiler with its place. A diagnostic outside the selected files keeps it.
fn reported(errors: &[P<tsrs_ast::Diagnostic>]) -> Result<Vec<Reported>> {
    tsrs_compiler::sort_and_deduplicate_diagnostics(errors)
        .into_iter()
        .map(|d| {
            let at = d
                .file()
                .zip(d.pos())
                .map(|(source, pos)| site_range(source, pos, pos))
                .transpose()?;
            Ok(Reported {
                code: format!("TS{}", d.code()),
                message: diagnostic(d),
                at,
            })
        })
        .collect()
}

fn inspect(request: Request) -> Result<Output> {
    let ctx = Context::background();
    let (context, _cancel) = ctx.with_timeout(Duration::from_secs(120));
    let mut gaps = Vec::new();
    let (project, installed_sources) = project::compile(&context, &request, &mut gaps)?;
    // Tolerated configuration diagnostics are limitations too: a project with one is no clean record.
    let configuration: Vec<Reported> = gaps
        .iter()
        .filter_map(|gap| {
            Some(Reported {
                code: gap.code.clone()?,
                message: gap.reason.clone(),
                at: gap.at.clone(),
            })
        })
        .collect();
    let program = project.program;
    // The CLI stops at the first failing phase. ArchKeel also needs independent errors.
    let mut errors = program.get_syntactic_diagnostics(&context, None);
    for &d in &errors {
        if let Some(source) = d
            .file()
            .filter(|s| project.selected.contains(relative(s.file_name())))
        {
            let path = relative(source.file_name());
            let at = d
                .pos()
                .map(|pos| site_range(source, pos, pos))
                .transpose()?;
            gaps.push(Gap::collection(
                format!("Syntax error in {path}: {}", diagnostic(d)),
                at,
            ));
        }
    }
    errors.extend(program.get_program_diagnostics());
    errors.extend(program.get_semantic_diagnostics(&context, None));
    errors.extend(program.get_global_diagnostics(&context));
    if program.options().get_emit_declarations() {
        errors.extend(program.get_declaration_diagnostics(&context, None));
    }
    let diagnostics = reported(&errors)?;
    let mut files = Vec::new();
    let mut routes = imports::Routes::new(&project);
    for &source in &project.files {
        let path = relative(source.file_name()).to_owned();
        files.push(Source {
            path,
            imports: imports::collect(&project, &mut routes, source, &mut gaps)?,
            runtime: runtime::collect(&project, source)?,
        });
    }
    let facts = declarations::collect(&project, &mut gaps)?;
    let pages = pages::collect(&project, &request.scope, &mut gaps)?;
    // A resolver can establish a path from file existence alone. Bind those local
    // targets to the same source tree before admission checks the import witnesses.
    for import in files.iter().flat_map(|file| &file.imports) {
        if let crate::imports::Resolution::Local {
            file,
            runtime_file,
            declaration_file,
        } = &import.target
        {
            for path in [Some(file), runtime_file.as_ref(), declaration_file.as_ref()]
                .into_iter()
                .flatten()
            {
                project.inputs.bind_target(path)?;
            }
        }
    }
    let inputs = project.inputs.finish(&request.root)?;
    if context.is_canceled() {
        return Err("compiler timeout".into());
    }
    let provider = Provider {
        typescript: tsrs_core::version(),
        tsconfig_sha256: inputs
            .iter()
            .find(|f| f.path == request.config)
            .ok_or("unmeasured configuration")?
            .sha256
            .clone(),
        tsconfig: request.config,
        diagnostics,
        configuration,
    };
    Ok(Output {
        scan: Scan {
            files,
            installed_sources,
            external_files: project.external_files,
            gaps,
            pages,
            bundler: project.bundler,
        },
        inputs,
        declarations: Document { provider, facts },
    })
}

pub(super) fn run(
    request: &TypeScriptRequest,
    scope: Scope,
    mode: Mode,
    read_scope: ReadScope,
) -> std::result::Result<Output, CollectorFailure> {
    let request = Request {
        root: request.source.root.clone(),
        config: request.resolver.tsconfig.clone(),
        scope,
        read_scope,
        mode,
    };
    compile(request)
}

fn compile(request: Request) -> std::result::Result<Output, CollectorFailure> {
    // Keep the host's thread-local scan budget and typed refusals. Standalone callers
    // have no collector thread and need a bounded stack of their own.
    if work::depth_limit().is_some() {
        return encode(request);
    }
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || work::bounded(|| encode(request)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "TypeScript compiler stopped".to_owned())?
}

fn encode(request: Request) -> std::result::Result<Output, CollectorFailure> {
    let output = inspect(request).map_err(|error| match error.downcast::<CollectorFailure>() {
        Ok(failure) => *failure,
        Err(other) => CollectorFailure::Invalid(other.to_string()),
    })?;
    let mut size = OutputSize(0);
    serde_json::to_writer(&mut size, &output).map_err(|error| error.to_string())?;
    size.check(&output.declarations.provider.tsconfig)?;
    Ok(output)
}

const MIB: usize = 1 << 20;
const OUTPUT_LIMIT: usize = 64 * MIB;

struct OutputSize(usize);

impl OutputSize {
    fn check(&self, project: &str) -> std::result::Result<(), CollectorFailure> {
        if self.0 <= OUTPUT_LIMIT {
            return Ok(());
        }
        let whole_mib = self.0 / MIB;
        // Round up so an oversized project never displays the same size as the limit.
        let tenths = whole_mib * 10 + (self.0 % MIB * 10).div_ceil(MIB);
        Err(CollectorFailure::Project(format!(
            "The TypeScript project {project} produces {}.{} MiB of index data. \
             The limit is {} MiB, so ArchKeel shows no callers for this project. \
             Scan a smaller TypeScript project to see its callers.",
            tenths / 10,
            tenths % 10,
            OUTPUT_LIMIT / MIB,
        )))
    }
}

impl std::io::Write for OutputSize {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
