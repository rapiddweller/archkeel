// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compile a script or its assembled fragments in a separate program.
use crate::compiler::inputs::{ROOT, Result};
use crate::compiler::project::Project;
use crate::compiler::runtime::Effect;
use crate::compiler::{imports, runtime};
use std::ops::Range;
use std::sync::Arc;
use tsrs_compiler::{ProgramOptions, new_compiler_host, new_program};
use tsrs_core::{CompilerOptions, ModuleDetectionKind, P, Tristate};
use tsrs_tsoptions::new_parsed_command_line;
use tsrs_vfs::vfstest;

pub(super) struct ScriptFacts {
    pub(super) effects: Vec<Effect>,
    pub(super) routes: Vec<(i64, Option<String>)>,
}

pub(super) fn inspect(
    project: &Project<'_>,
    code: &str,
    module: bool,
    ranges: Option<&[Range<u32>]>,
) -> Result<Option<ScriptFacts>> {
    let name = "/work/script.js";
    let fs = vfstest::from_map([(name, code.as_bytes().to_vec())], true);
    let options = CompilerOptions {
        allow_js: Tristate::True,
        no_lib: Tristate::True,
        no_resolve: Tristate::True,
        module_detection: ModuleDetectionKind::Legacy,
        types: Some(Vec::new()),
        ..Default::default()
    };
    let config = new_parsed_command_line(
        P::new(options),
        vec![name.to_owned()],
        Vec::new(),
        Default::default(),
    );
    let host = new_compiler_host(ROOT, Arc::new(fs), "", None, None, None);
    let mut opts = ProgramOptions::new(P::new(config), host);
    opts.single_threaded = Tristate::True;
    opts.skip_module_resolution = true;
    let program = new_program(project.context, opts).map_err(|e| e.to_string())?;
    let source = program
        .get_source_file(name)
        .ok_or("missing script source")?;
    crate::compiler::project::depth(
        source,
        archkeel_snapshot::work::depth_limit().ok_or("missing script budget")?,
    )?;
    let mut checker = program.get_type_checker_for_file_exclusive(project.context, source);
    let observed = runtime::collect_page(&mut checker, source, module, ranges)?;
    if !observed.valid {
        return Ok(None);
    }
    Ok(Some(ScriptFacts {
        effects: observed.effects,
        routes: if ranges.is_none() {
            imports::script_routes(source)?
        } else {
            Vec::new()
        },
    }))
}
