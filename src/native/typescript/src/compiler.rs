// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One compiler program per measured TypeScript project.

#[cfg(test)]
mod current;
mod declarations;
mod imports;
mod inputs;
mod location;
mod pages;
mod project;
mod runtime;
#[cfg(test)]
mod tests;

use archkeel_facts::request::TypeScriptRequest;
use archkeel_snapshot::work;
pub(super) use inputs::Scope;
use inputs::{Measured, Mode, Request, Result, relative};
use location::{Gap, diagnostic, site_range};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tsrs_compiler::Context;

#[derive(Serialize)]
struct Source {
    path: String,
    imports: Vec<imports::Import>,
    runtime: runtime::Runtime,
}

#[derive(Serialize)]
struct Scan {
    files: Vec<Source>,
    installed_sources: BTreeSet<String>,
    gaps: Vec<Gap>,
    pages: pages::Pages,
    bundler: bool,
}

#[derive(Serialize)]
struct Provider {
    typescript: &'static str,
    tsconfig: String,
    tsconfig_sha256: String,
    diagnostics: BTreeMap<String, usize>,
}

#[derive(Serialize)]
struct Document {
    provider: Provider,
    #[serde(flatten)]
    facts: declarations::Declarations,
}

#[derive(Serialize)]
struct Output {
    scan: Scan,
    inputs: Vec<Measured>,
    declarations: Document,
}

fn inspect(mut request: Request) -> Result<Output> {
    let ctx = Context::background();
    let (context, _cancel) = ctx.with_timeout(Duration::from_secs(120));
    let mut gaps = Vec::new();
    let (project, installed_sources) = project::compile(&context, &mut request, &mut gaps)?;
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
    let mut diagnostics = BTreeMap::new();
    for d in tsrs_compiler::sort_and_deduplicate_diagnostics(&errors) {
        *diagnostics.entry(format!("TS{}", d.code())).or_default() += 1;
    }
    let mut files = Vec::new();
    let mut installed = imports::Installed::default();
    for &source in &project.files {
        let path = relative(source.file_name()).to_owned();
        files.push(Source {
            path,
            imports: imports::collect(&project, source, &mut installed, &mut gaps)?,
            runtime: runtime::collect(&project, source)?,
        });
    }
    imports::finish(&project, &mut installed, &mut gaps)?;
    let facts = declarations::collect(&project, &mut gaps)?;
    let pages = pages::collect(&project, &request.scope, &mut gaps)?;
    let inputs = project.inputs.checked()?;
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
    };
    Ok(Output {
        scan: Scan {
            files,
            installed_sources,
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
    exports: bool,
    inventory: Option<&str>,
) -> std::result::Result<Vec<u8>, String> {
    let request = Request {
        root: request.snapshot.root.clone(),
        config: request.resolver.tsconfig.clone(),
        scope,
        inventory: inventory.map(|paths| paths.split_terminator('\0').map(str::to_owned).collect()),
        mode: if inventory.is_some() {
            Mode::CodeIndex
        } else if exports {
            Mode::Exports
        } else {
            Mode::Verification
        },
    };
    compile(request)
}

fn compile(request: Request) -> std::result::Result<Vec<u8>, String> {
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

fn encode(request: Request) -> std::result::Result<Vec<u8>, String> {
    let output = inspect(request).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(&output).map_err(|e| e.to_string())?;
    if bytes.len() > 64 << 20 {
        return Err("provider_output_limit: excessive TypeScript output".to_owned());
    }
    Ok(bytes)
}
