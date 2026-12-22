// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Source evidence for a direct stdlib process launch.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{ProcessLaunch, Target};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::{Expr, ExprCall};

use super::super::found::Source;
use super::super::reader::Reader;

pub(super) fn remember(
    runs: &mut HashMap<String, HashMap<String, EvidenceId>>,
    record: &Record<ImportFact>,
    target: &Target,
) {
    let ImportFact::Import(data) = record.payload() else {
        return;
    };
    let (Some(name), Some(site)) = (&data.binding, record.evidence_ids.first()) else {
        return;
    };
    if matches!(target, Target::Builtin { name, .. } if name == "subprocess")
        && data.module_level_import
        && data.symbols_known
        && data.source_binding_unique == Some(true)
        && data.symbol.as_deref() == Some("run")
    {
        runs.entry(data.source_module.as_str().to_owned())
            .or_default()
            .insert(name.clone(), site.clone());
    }
}

pub(super) fn observe(
    reader: &mut Reader<'_, '_>,
    call: &ExprCall,
    runs: &HashMap<String, EvidenceId>,
    source: Option<&Source<'_>>,
    hidden: &HashSet<String>,
) -> Option<ProcessLaunch> {
    let name = call.func.as_name_expr()?.id.as_str();
    if hidden.contains(name) {
        return None;
    }
    let import = runs.get(name)?;
    Some(ProcessLaunch {
        source: source.map(|s| FactId::new(s.id.as_str())),
        call: EvidenceId::new(reader.evidence(call)),
        import: import.clone(),
        executable: absolute_program(call),
    })
}

fn absolute_program(call: &ExprCall) -> Option<String> {
    let ([Expr::List(argv)], []) = (
        call.arguments.args.as_ref(),
        call.arguments.keywords.as_ref(),
    ) else {
        return None;
    };
    let Some(Expr::StringLiteral(path)) = argv.elts.first() else {
        return None;
    };
    let path = path.value.to_str();
    // Absolute POSIX paths select a written location without PATH or a working-directory choice.
    (path.starts_with('/')
        && path[1..]
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
        && !path.contains('\0'))
    .then(|| path.to_owned())
}
