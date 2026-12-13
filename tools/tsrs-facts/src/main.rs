// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One isolated compiler process per TypeScript acceptance run.
#![forbid(unsafe_code)]

mod declarations;
mod imports;
mod inputs;
mod location;
mod pages;
mod project;
mod runtime;
#[cfg(test)]
mod tests;

use archkeel_snapshot::work;
use location::{Place, place, place_at, site, site_range, text};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::time::Duration;
use tsrs_ast::{Diagnostic, SourceFile};
use tsrs_compiler::{Context, Program};
use tsrs_core::P;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const ROOT: &str = "/work";

fn relative(file: &str) -> &str {
    file.strip_prefix("/work/").unwrap_or(file)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    CodeIndex,
    Verification,
    Exports,
}

#[derive(Deserialize)]
struct Scope {
    roots: Vec<String>,
    tests: Vec<String>,
    excluded: BTreeSet<String>,
    bundler: bool,
    page_inputs: Vec<pages::PageInput>,
    assembly: Option<pages::AssemblyRequest>,
    depth: Option<usize>,
}

struct Request {
    root: String,
    config: String,
    mode: Mode,
    scope: Scope,
    inventory: Option<BTreeSet<String>>,
}

impl Request {
    fn new(root: String) -> Self {
        Self {
            root,
            config: "tsconfig.json".to_owned(),
            mode: Mode::CodeIndex,
            inventory: None,
            scope: Scope {
                roots: vec![".".into()],
                tests: vec![],
                excluded: BTreeSet::new(),
                bundler: false,
                page_inputs: vec![],
                assembly: None,
                depth: None,
            },
        }
    }

    fn parse() -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let mut request = Self::new(args.next().ok_or("missing project root")?);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--code-index" => request.mode = Mode::CodeIndex,
                "--verification" => request.mode = Mode::Verification,
                "--exports" => request.mode = Mode::Exports,
                "--test" => request.scope.tests.push(args.next().ok_or("missing test")?),
                "--tsconfig" => request.config = args.next().ok_or("missing configuration")?,
                "--scope" => {
                    request.scope = serde_json::from_slice(&std::fs::read(
                        args.next().ok_or("missing scope")?,
                    )?)?
                }
                "--inputs" => {
                    request.inventory = Some(
                        std::fs::read_to_string(args.next().ok_or("missing inputs")?)?
                            .split_terminator('\0')
                            .map(str::to_owned)
                            .collect(),
                    )
                }
                _ => return Err(format!("unknown option: {arg}").into()),
            }
        }
        Ok(request)
    }
}

struct Project<'a> {
    installed: std::cell::RefCell<imports::Installed>,
    root: &'static str,
    inputs: std::sync::Arc<inputs::Inputs>,
    input_errors: Vec<String>,

    context: &'a Context,
    program: &'static Program,
    files: Vec<P<SourceFile>>,
    selected: BTreeSet<String>,
    excluded: BTreeSet<String>,
    bundler: bool,
    mode: Mode,
}

impl Project<'_> {
    fn identity(&self, name: &str) -> String {
        let real = self.program.host().fs().realpath(&format!("{ROOT}/{name}"));
        relative(&real).to_owned()
    }
    fn page_text(&self, name: &str) -> Option<String> {
        String::from_utf8(self.inputs.bytes(name)?).ok()
    }
}

#[derive(Serialize)]
struct Measured {
    path: String,
    sha256: String,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Collection,
    Resolution,
}

#[derive(Serialize)]
struct Gap {
    kind: Kind,
    reason: String,
    at: Option<Place>,
}

impl Gap {
    fn resolution(reason: impl Into<String>, at: Option<Place>) -> Self {
        Self {
            kind: Kind::Resolution,
            reason: reason.into(),
            at,
        }
    }
    fn collection(reason: impl Into<String>, at: Option<Place>) -> Self {
        Self {
            kind: Kind::Collection,
            reason: reason.into(),
            at,
        }
    }
}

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
#[serde(tag = "status", rename_all = "snake_case")]
enum Output {
    Success {
        scan: Scan,
        inputs: Vec<Measured>,
        declarations: Document,
    },
}

fn diagnostic(d: P<Diagnostic>) -> String {
    let mut bytes = Vec::new();
    tsrs_compiler::diagnosticwriter::write_flattened_diagnostic_message(&mut bytes, d, "\n");
    format!(
        "TS{}: {}",
        d.code(),
        String::from_utf8_lossy(&bytes).replace("/work/", "./")
    )
}

fn inspect(request: Request) -> Result<Output> {
    let ctx = Context::background();
    let (context, _cancel) = ctx.with_timeout(Duration::from_secs(120));
    let mut gaps = Vec::new();
    let (project, installed_sources) = project::compile(&context, &request, &mut gaps)?;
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
    for &source in &project.files {
        let path = relative(source.file_name()).to_owned();
        files.push(Source {
            path,
            imports: imports::collect(&project, source, &mut gaps)?,
            runtime: runtime::collect(&project, source)?,
        });
    }
    imports::finish(&project, &mut gaps)?;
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
    Ok(Output::Success {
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

fn execute() -> Result<()> {
    let request = Request::parse()?;
    let result = work::bounded(|| inspect(request)).map_err(|e| e.to_string())??;
    let mut out = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out, &result)?;
    out.flush()?;
    Ok(())
}

fn main() -> std::process::ExitCode {
    // The compiler owns process-lifetime arenas. Each request ends with this worker.
    let result = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(|| execute().map_err(|e| e.to_string()))
        .map_err(|e| e.to_string())
        .and_then(|worker| worker.join().map_err(|_| "compiler panic".to_owned())?);
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
