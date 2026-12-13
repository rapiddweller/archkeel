// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compare native compiler signatures on isolated fixtures. This binary is never a collector.
#![forbid(unsafe_code)]

use archkeel_snapshot::{Entry, RootCheck, Snapshot, paths::join, work};
use serde::Serialize;
use std::{
    env,
    io::{self, Write},
    path::Path,
    sync::Arc,
    time::Duration,
};
use tsrs_ast::{Kind, Node, SourceFile, get_source_file_of_node};
use tsrs_compiler::{Context, Program};
use tsrs_core::{P, collections::Set};
use tsrs_project::{APISnapshotRequest, SessionInit, SessionOptions, new_snapshot_host};
use tsrs_vfs::{bundled, vfstest};

#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// tsrs tracks compiler programs separately from Arc references.
struct Lease(Arc<tsrs_project::Snapshot>);
impl Drop for Lease {
    fn drop(&mut self) {
        self.0.deref();
    }
}

#[derive(Serialize, Debug, PartialEq)]
struct Span {
    file: String,
    start: u32,
    end: u32,
}

impl Span {
    fn at(node: P<Node>, source: P<SourceFile>) -> Result<Self> {
        node.pos().source_offset().ok_or("synthetic start")?;
        Ok(Self {
            file: source.file_name().to_owned(),
            start: tsrs_scanner::get_token_pos_of_node(node, source, false),
            end: node.end().source_offset().ok_or("synthetic end")?,
        })
    }
}

#[derive(Serialize, Debug, PartialEq)]
struct Site {
    call: Span,
    declaration: Option<Span>,
}

#[derive(Serialize, Debug)]
struct Evidence {
    config: String,
    files: usize,
    count: usize,
    sites: Vec<Site>,
}

fn inputs(root: &str, comparison: Option<&Path>) -> Result<SessionInit> {
    let mut snapshot = Snapshot::open_root(root)?;
    if snapshot.check_root(".") != RootCheck::Contained {
        return Err("invalid snapshot root".into());
    }
    let mut files = Vec::new();
    let mut dirs = vec![".".to_string()];
    while let Some(dir) = dirs.pop() {
        let entries = snapshot
            .listing(&dir)
            .ok_or_else(|| format!("incomplete listing: {dir}"))?;
        for (name, kind) in entries {
            if name == ".git" {
                continue;
            }
            let path = join(&dir, &name);
            match kind {
                Entry::Directory => dirs.push(path),
                Entry::File => {
                    let bytes = snapshot.read_walked(&path).ok_or_else(|| {
                        snapshot
                            .size_gap(&path)
                            .unwrap_or_else(|| format!("unavailable source: {path}"))
                    })?;
                    files.push((format!("/work/{path}"), bytes));
                }
                _ => return Err(format!("non-regular input: {path}").into()),
            }
        }
    }
    if let Some(path) = comparison {
        if files.iter().any(|(name, _)| name == COMPARISON) {
            return Err("comparison configuration collides with project".into());
        }
        let path = std::path::absolute(path)?;
        let dir = path
            .parent()
            .and_then(Path::to_str)
            .ok_or("missing configuration directory")?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("missing configuration name")?;
        let mut extra = Snapshot::open_root(dir)?;
        if extra.check_root(".") != RootCheck::Contained {
            return Err("invalid configuration directory".into());
        }
        files.push((
            COMPARISON.to_owned(),
            extra
                .read_walked(name)
                .ok_or("unavailable comparison configuration")?,
        ));
    }
    Ok(SessionInit {
        background_ctx: Context::background(),
        options: Arc::new(SessionOptions {
            current_directory: "/work".to_owned(),
            default_library_path: bundled::lib_path(),
            initial_workspace_roots: Some(vec!["/work".to_owned()]),
            run_external_code: false,
            ..Default::default()
        }),
        fs: Arc::new(bundled::wrap_fs(vfstest::from_map(files, true))),
        client: None,
        logger: None,
        npm_executor: None,
        spawner: None,
        content_mapper_logger: None,
        parse_cache: None,
        content_mapped_parse_cache: None,
    })
}

const COMPARISON: &str = "/work/__tsrs_comparison__.json";

fn run(root: &str, comparison: Option<&Path>) -> Result<Evidence> {
    let init = work::bounded(|| inputs(root, comparison)).map_err(|e| e.to_string())??;
    let config = if comparison.is_some() {
        COMPARISON
    } else {
        "/work/tsconfig.json"
    };
    let (ctx, _cancel) = init.background_ctx.with_timeout(Duration::from_secs(120));
    let host = new_snapshot_host(&init);
    let mut projects = Set::new();
    projects.add(config.to_owned());
    let request = APISnapshotRequest {
        open_projects: Some(projects),
        ensure_all_programs: true,
        ..Default::default()
    };
    let result = {
        let root = Lease(host.new_root_snapshot());
        host.clone_snapshot(&ctx, &root.0, Default::default(), Some(Arc::new(request)))
    };
    let snapshot = Lease(result.map_err(|(failed, e)| {
        failed.deref();
        e.message
    })?);
    let evidence = inspect(&ctx, &snapshot.0, config);
    drop(snapshot);
    if host.program_counter.len() != 0 {
        return Err("unreleased compiler program".into());
    }
    evidence
}

fn inspect(ctx: &Context, snapshot: &tsrs_project::Snapshot, config: &str) -> Result<Evidence> {
    let project = snapshot
        .project_collection
        .projects()
        .into_iter()
        .find(|p| p.config_file_name() == config)
        .ok_or("missing configured project")?;
    let program = project.get_program().ok_or("no program for project")?;
    let mut errors = program.get_config_file_parsing_diagnostics();
    errors.extend(program.get_options_diagnostics());
    if !errors.is_empty() {
        for d in errors {
            eprintln!("TS{} {} {:?}", d.code(), d.message_text(), d.message_args());
        }
        return Err("invalid compiler configuration".into());
    }
    let line = program.command_line();
    let roots = line.file_names_by_path();
    let mut sites = Vec::new();
    let mut files = 0;
    for &source in program.source_files() {
        if roots.contains_key(source.path()) && !source.is_declaration_file() {
            files += 1;
            calls(ctx, program, source, &mut sites)?;
        }
    }
    if files == 0 {
        return Err("no configured executable sources".into());
    }
    sites.sort_unstable_by(|a, b| {
        (&a.call.file, a.call.start, a.call.end).cmp(&(&b.call.file, b.call.start, b.call.end))
    });
    Ok(Evidence {
        config: config.to_owned(),
        files,
        count: sites.len(),
        sites,
    })
}

fn calls(
    ctx: &Context,
    program: &'static Program,
    source: P<SourceFile>,
    sites: &mut Vec<Site>,
) -> Result<()> {
    let mut checker = program.get_type_checker_for_file_exclusive(ctx, source);
    let mut queue = vec![source.as_node()];
    while let Some(node) = queue.pop() {
        if ctx.is_canceled() {
            return Err("timeout".into());
        }
        if matches!(node.kind(), Kind::CallExpression | Kind::NewExpression) {
            let sig = checker.get_resolved_signature_exported(node);
            let declaration = sig
                .declaration()
                .map(|d| {
                    let owner = get_source_file_of_node(d).ok_or("declaration has no source")?;
                    Span::at(d, owner)
                })
                .transpose()?;
            sites.push(Site {
                call: Span::at(node, source)?,
                declaration,
            });
        }
        node.for_each_child(&mut |n| {
            queue.push(n);
            false
        });
    }
    Ok(())
}

fn main() -> std::result::Result<(), String> {
    let mut args = env::args().skip(1);
    let usage = "usage: archkeel-tsrs-facts ROOT [--comparison-config FILE]";
    let root = args.next().ok_or(usage)?;
    let comparison = match args.next().as_deref() {
        None => None,
        Some("--comparison-config") => Some(args.next().ok_or(usage)?),
        _ => return Err(usage.into()),
    };
    if args.next().is_some() {
        return Err(usage.into());
    }
    let evidence = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || run(&root, comparison.as_deref().map(Path::new)).map_err(|e| e.to_string()))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "compiler panic")??;
    let mut out = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out, &evidence).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())
}
