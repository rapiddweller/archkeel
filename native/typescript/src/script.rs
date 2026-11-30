// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The script facts of one file (AD-340, PR 4.3a-4): what `parse._script_globals`,
//! `_script_declarations`, `_script_aliases`, `_script_factories`, `_script_destructures` and
//! `_script_namespaces` put into `Syntax`. They read the tree of the file after the walk, because
//! they need the bindings of every scope.

use std::rc::Rc;

use tree_sitter::Node;

use crate::layout::Layout;
use crate::script_host::needs_host;
use crate::script_publish::globals;
use crate::script_syntax::Producer;
use crate::script_tree::Tree;
use crate::script_types::Script;
use crate::source::Span;
use crate::tree::cx::Cx;
use crate::umd::Templates;
use crate::walk::Syntax;

/// The script facts of a file whose other facts are in `syntax`, and the places where a scope that
/// binds names cannot be known (a concern of a global script).
pub(crate) fn read<'t>(
    cx: Cx,
    root: Node<'t>,
    layout: Layout<'t>,
    syntax: &Syntax,
    templates: &Templates,
) -> (Script, Vec<Span>) {
    let mut tree = Tree::from_layout(cx, root, layout);
    let nodes = Rc::clone(&tree.nodes);
    Tree::bind_names(
        &mut tree,
        &nodes,
        &syntax.import_bindings,
        syntax.module_file(),
    );
    let module_syntax = syntax.module_syntax;
    let producer_value = Producer::new(
        &tree,
        &syntax.definitions,
        &syntax.scopes,
        module_syntax,
        templates,
    );
    let producer: &Producer = &producer_value;
    let (mut globals, mut writes) = globals(producer);
    let declared = producer.declarations();
    let known: std::collections::HashSet<&crate::script_types::Write> = writes.iter().collect();
    let checked: Vec<_> = declared
        .checked
        .iter()
        .filter(|w| !known.contains(w))
        .cloned()
        .collect();
    writes.extend(checked);
    for item in &mut globals {
        if let Some(members) = declared.members.get(&item.span) {
            item.source_members.clone_from(members);
        }
    }
    let mut script = Script {
        writes,
        source_writes: declared.writes,
        fresh_writes: declared.fresh_writes,
        write_paths: declared.paths,
        plain_member_paths: declared.plain_member_paths,
        top_level_write_paths: declared.top_level_paths,
        amplified: declared.amplified,
        host_entry: needs_host(producer),
        contained_reads: crate::script_host::contained_reads(producer),
        blockers: declared.blockers.clone(),
        amp_blockers: declared.amp_blockers.clone(),
        unlabelled_empty: declared.unlabelled_empty,
        patches: producer.member_patches(),
        ..Script::default()
    };
    let mut ambiguous = Vec::new();
    if syntax.script_mode() {
        let listed = nodes
            .iter()
            .filter(|node| tree.ambiguous.contains(&node.id()));
        ambiguous = listed.map(|node| tree.span(*node)).collect();
        script.globals = globals;
        script.aliases = producer.aliases();
        script.factories = producer.factories();
        script.destructures = producer.destructures();
        script.namespaces = producer.namespaces();
    }
    (script, ambiguous)
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
