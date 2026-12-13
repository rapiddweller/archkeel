// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect declarations and call sites from the TypeScript compiler program.

mod calls;
mod exports;
mod inventory;
mod runners;
mod shapes;

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use tsrs_ast::{Kind, Node, NodeFlags, SourceFile, Symbol, SymbolFlags};
use tsrs_checker::Checker;
use tsrs_core::P;

use crate::compiler::project::in_project;
use crate::compiler::{Gap, Mode, Place, Project, Result, place, text};
use calls::Call;
use inventory::Record;
use runners::Runners;

#[derive(Serialize)]
pub(in crate::compiler) struct Declarations {
    symbols: Vec<Declaration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    calls: Option<Vec<Call>>,
    gaps: Vec<DeclarationGap>,
}

#[derive(Serialize, Clone)]
#[serde(untagged)]
enum Citation {
    Span(Place),
    Line { file: String, line: i64 },
}

#[derive(Serialize)]
struct DeclarationGap {
    cause: &'static str,
    reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<Citation>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Access {
    Public,
    Protected,
    Private,
}

#[derive(Serialize)]
struct Declaration {
    module: String,
    name: String,
    declared_name: String,
    declaration: Citation,
    exported: bool,
    alias: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    alias_site: Option<Citation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<Citation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visibility: Option<Access>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_test: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_static: Option<bool>,
    #[serde(flatten)]
    record: Record,
}

struct FileDeclarations<'a, 'project> {
    project: &'a Project<'project>,
    source: P<SourceFile>,
    checker: &'a mut Checker,
    output: &'a mut Declarations,
}

pub(in crate::compiler) fn collect(
    project: &Project<'_>,
    gaps: &mut Vec<Gap>,
) -> Result<Declarations> {
    let index = project.mode == Mode::CodeIndex;
    let mut output = Declarations {
        symbols: Vec::new(),
        calls: index.then(Vec::new),
        gaps: project
            .input_errors
            .iter()
            .map(|reason| DeclarationGap {
                cause: "compiler_input",
                reason: reason.clone(),
                at: None,
            })
            .collect(),
    };
    let mut anchors = HashMap::new();
    let mut pending = Vec::new();
    let mut runners = Runners::default();
    for &source in &project.files {
        let mut checker = project
            .program
            .get_type_checker_for_file_exclusive(project.context, source);
        let mut file = FileDeclarations {
            project,
            source,
            checker: &mut checker,
            output: &mut output,
        };
        if project.mode == Mode::Exports {
            file.exports()?;
        } else {
            file.selected(&mut anchors, &mut pending, &mut runners, gaps)?;
        }
    }
    if let Some(calls) = &mut output.calls {
        calls::collect(project, &anchors, pending, &output.symbols, calls)?;
    }
    Ok(output)
}

impl FileDeclarations<'_, '_> {
    fn citation(&self, node: P<Node>) -> Result<Citation> {
        let at = place(node)?;
        Ok(if self.project.mode == Mode::Exports {
            Citation::Line {
                file: at.file,
                line: at.line,
            }
        } else {
            Citation::Span(at)
        })
    }

    fn gap(&mut self, cause: &'static str, reason: String, at: Option<Citation>) {
        self.output.gaps.push(DeclarationGap { cause, reason, at });
    }

    fn module_exports(&mut self) -> Vec<P<Symbol>> {
        self.checker
            .get_symbol_at_location_exported(self.source.as_node())
            .map_or_else(Vec::new, |module| {
                self.checker.get_exports_of_module_exported(module)
            })
    }

    fn selected(
        &mut self,
        anchors: &mut HashMap<P<Node>, Place>,
        pending: &mut Vec<calls::Pending>,
        runners: &mut Runners,
        gaps: &mut Vec<Gap>,
    ) -> Result<()> {
        let exports: HashSet<_> = self
            .module_exports()
            .into_iter()
            .map(|symbol| unalias(self.checker, symbol))
            .collect();
        let mut classes = HashMap::new();
        let mut tests = HashMap::<_, Vec<usize>>::new();
        let index = self.project.mode == Mode::CodeIndex;
        let mut stack = vec![(self.source.as_node(), None, None)];
        while let Some((node, caller, outer)) = stack.pop() {
            if self.project.context.is_canceled() {
                return Err("TypeScript declaration collection timed out".into());
            }
            let label = if index {
                runners.label(self, node, gaps)?
            } else {
                None
            };
            let owner = self.publish_selected(node, label, &exports, &classes)?;
            if let (Some((row, _, _)), Some(label)) = (&owner, label) {
                tests.entry(label).or_default().push(*row);
            }
            if let Some((row, _, _)) = &owner
                && node.kind() == Kind::ClassDeclaration
            {
                classes.insert(node, *row);
            }
            if let Some((_, source, at)) = &owner
                && index
                && tsrs_ast::is_function_like_declaration(node)
                && !tsrs_ast::is_accessor(node)
                && (source.kind() != Kind::VariableDeclaration || is_const(*source))
            {
                anchors.insert(*source, at.clone());
            }
            if let Some(caller) = caller
                && matches!(node.kind(), Kind::CallExpression | Kind::NewExpression)
            {
                pending.push(calls::Pending {
                    source: self.source,
                    node,
                    caller,
                });
            }
            let owner = owner
                .filter(|_| index && tsrs_ast::is_function_like_declaration(node))
                .map(|(row, _, _)| row);
            let mut children = node.iter_children();
            children.reverse();
            stack.extend(children.into_iter().map(|child| {
                let scope = child_scope(node, child, caller, outer, owner);
                (child, scope, caller)
            }));
        }
        for &row in tests.values().filter(|rows| rows.len() > 1).flatten() {
            if let Some(symbol) = self.output.symbols.get_mut(row)
                && let Citation::Span(at) = &symbol.declaration
            {
                symbol
                    .name
                    .push_str(&format!(" [{}:{}]", at.line, at.column));
            }
        }
        Ok(())
    }

    fn publish_selected(
        &mut self,
        node: P<Node>,
        label: Option<&str>,
        exports: &HashSet<P<Symbol>>,
        classes: &HashMap<P<Node>, usize>,
    ) -> Result<Option<(usize, P<Node>, Place)>> {
        let index = self.project.mode == Mode::CodeIndex;
        let Some(identity) = Selected::of(node, index) else {
            return Ok(None);
        };
        let Selected {
            source,
            member,
            suffix,
            prefix,
            kind,
        } = identity;
        let parent = source
            .parent()
            .and_then(|p| classes.get(&p))
            .and_then(|row| self.output.symbols.get(*row));
        if member && parent.is_none() {
            return Ok(None);
        }
        let parent = parent.filter(|_| member);
        let (parent, parent_export) = (
            parent.map(|row| row.declaration.clone()),
            parent.is_none_or(|row| row.exported),
        );
        let modifiers = tsrs_ast::get_combined_modifier_flags(source);
        let is_export = source
            .name()
            .and_then(|name| self.checker.get_symbol_at_location_exported(name))
            .is_some_and(|symbol| exports.contains(&symbol));
        let visibility = if member {
            inventory::visibility(source)
        } else if is_export {
            Access::Public
        } else {
            Access::Private
        };
        let at = place(node)?;
        let base = match (label, source.name(), source.kind()) {
            (Some(label), _, _) => label.to_owned(),
            (None, Some(name), _) => format!("{prefix}{}", text(name)?),
            (None, None, Kind::Constructor) => "constructor".to_owned(),
            (None, None, _) if suffix => "<callback>".to_owned(),
            _ => return Ok(None),
        };
        let mut name = base.replace('%', "%25").replace('.', "%2E");
        if suffix && label.is_none() {
            name.push_str(&format!(" [{}:{}]", at.line, at.column));
        }
        let Some(record) = self.record(node, kind, &name)? else {
            return Ok(None);
        };
        let row = self.output.symbols.len();
        self.output.symbols.push(Declaration {
            module: at.file.clone(),
            name,
            declared_name: base,
            declaration: Citation::Span(at.clone()),
            exported: parent_export && matches!(visibility, Access::Public),
            alias: false,
            alias_site: None,
            parent,
            visibility: Some(visibility),
            is_test: Some(label.is_some()),
            is_static: member.then(|| modifiers.contains(tsrs_ast::ModifierFlags::Static)),
            record,
        });
        Ok(Some((row, source, at)))
    }
}

struct Selected {
    source: P<Node>,
    member: bool,
    suffix: bool,
    prefix: &'static str,
    kind: Kind,
}

impl Selected {
    fn of(node: P<Node>, index: bool) -> Option<Self> {
        let kind = node.kind();
        let parent = node.parent()?;
        let accessor = index && tsrs_ast::is_accessor(node) && node.body().is_some();
        let inline = inline_function(Some(node)).is_some() || accessor;
        let field = inline && index && inventory::callable_field(parent);
        let variable = inline
            && parent.kind() == Kind::VariableDeclaration
            && parent.initializer() == Some(node);
        let member = field
            || matches!(kind, Kind::MethodDeclaration | Kind::Constructor)
            || (accessor && parent.kind() == Kind::ClassDeclaration);
        if (member || kind == Kind::FunctionDeclaration) && node.body().is_none() {
            return None;
        }
        let source = if variable || field { parent } else { node };
        if kind == Kind::VariableDeclaration && inline_function(node.initializer()).is_some() {
            return None;
        }
        let prefix = match kind {
            Kind::GetAccessor if accessor => "get ",
            Kind::SetAccessor if accessor => "set ",
            _ => "",
        };
        let kind = if member {
            Kind::MethodDeclaration
        } else if inline {
            Kind::FunctionDeclaration
        } else {
            kind
        };
        if !matches!(
            kind,
            Kind::FunctionDeclaration
                | Kind::MethodDeclaration
                | Kind::VariableDeclaration
                | Kind::EnumDeclaration
                | Kind::InterfaceDeclaration
                | Kind::ClassDeclaration
                | Kind::TypeAliasDeclaration
        ) {
            return None;
        }
        Some(Self {
            source,
            member,
            suffix: inline && !variable && !field,
            prefix,
            kind,
        })
    }
}

fn child_scope(
    node: P<Node>,
    child: P<Node>,
    caller: Option<usize>,
    outer: Option<usize>,
    owner: Option<usize>,
) -> Option<usize> {
    if child.kind() == Kind::Decorator {
        return outer;
    }
    if tsrs_ast::is_function_like(node) && node.name() != Some(child) {
        return owner;
    }
    if node.kind() == Kind::PropertyDeclaration
        && node.initializer() == Some(child)
        && !node
            .modifier_flags()
            .contains(tsrs_ast::ModifierFlags::Static)
    {
        return None;
    }
    caller
}

fn inline_function(node: Option<P<Node>>) -> Option<P<Node>> {
    node.filter(|n| matches!(n.kind(), Kind::ArrowFunction | Kind::FunctionExpression))
}

fn is_const(node: P<Node>) -> bool {
    node.parent()
        .is_some_and(|n| n.flags().contains(NodeFlags::Const))
}

fn unalias(checker: &mut Checker, symbol: P<Symbol>) -> P<Symbol> {
    if symbol.flags().contains(SymbolFlags::Alias) {
        checker.get_aliased_symbol(symbol)
    } else {
        symbol
    }
}
