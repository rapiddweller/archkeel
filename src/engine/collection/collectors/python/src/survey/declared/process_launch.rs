// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Source evidence for a direct stdlib process launch.

use std::collections::HashMap;

use archkeel_facts::envelope::Target;
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::{Expr, ExprCall};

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

pub(super) fn absolute_program(call: &ExprCall) -> Option<String> {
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
