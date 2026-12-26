// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect declarations and call sites from the TypeScript compiler program.

mod admission;
mod calls;
mod exports;
mod facts;
mod inventory;
mod model;
mod runners;
mod session;
mod shapes;

use std::collections::{HashMap, HashSet};

use archkeel_facts::limitation::TypescriptCause;
use tsrs_ast::{Kind, Node, Symbol};
use tsrs_core::P;

use crate::compiler::inputs::{Mode, Result};
use crate::compiler::location::{Gap, Place, place, text};
use crate::compiler::project::Project;
pub(in crate::compiler) use model::Declarations;
use model::{Access, Citation, Declaration, DeclarationGap};
use runners::Runners;
use session::{FileDeclarations, inline_function, is_const, unalias};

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
                cause: TypescriptCause::CompilerInput,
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
        let mut holders = Holders::default();
        let mut tests = HashMap::<_, Vec<usize>>::new();
        let index = self.project.mode == Mode::CodeIndex;
        // `None` as a caller: the code runs in a body that has no recorded definition.
        let mut stack = vec![(
            self.source.as_node(),
            Some(calls::Caller::File),
            None,
            Lexical::Module,
        )];
        while let Some((node, caller, outer, lexical)) = stack.pop() {
            if self.project.context.is_canceled() {
                return Err("TypeScript declaration collection timed out".into());
            }
            let label = if index {
                runners.label(self, node, gaps)?
            } else {
                None
            };
            let owner = self.publish_selected(node, label, &exports, &holders.members, lexical)?;
            // A declaration in a function body must never become a module-level symbol. Its
            // owner is the published function, or `Local` when that function has no row.
            let lexical = match &owner {
                Some((row, _, _)) if tsrs_ast::is_function_like_declaration(node) => {
                    Lexical::Owned(*row)
                }
                _ if tsrs_ast::is_function_like(node)
                    || node.kind() == Kind::ClassStaticBlockDeclaration =>
                {
                    Lexical::Local
                }
                _ => lexical,
            };
            if let (Some((row, _, _)), Some(label)) = (&owner, label) {
                tests.entry(label).or_default().push(*row);
            }
            if let Some((row, source, at)) = &owner {
                holders.hold(node, *row);
                holders.anchor(anchors, node, (*source, at), self.source, index);
            }
            holders.note_write(self.checker, node);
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
            // An instance field initializer runs when its class constructs an object.
            let class = (node.kind() == Kind::PropertyDeclaration)
                .then(|| node.parent())
                .flatten()
                .and_then(|class| holders.members.get(&class).copied());
            let mut children = node.iter_children();
            children.reverse();
            stack.extend(children.into_iter().map(|child| {
                let scope = child_scope(node, child, (caller, outer), owner, class);
                (child, scope, caller, lexical)
            }));
        }
        holders.anchor_unwritten(self.checker, anchors);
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
        lexical: Lexical,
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
        // Without a variable that holds the object, its method has no owner row. It keeps its
        // location, as an inline callback does (AD-4403).
        let unheld = index && unheld_method(source, classes);
        if member && parent.is_none() && !unheld {
            return Ok(None);
        }
        let (member, suffix, kind) = if unheld {
            (false, true, Kind::FunctionDeclaration)
        } else {
            (member, suffix, kind)
        };
        let parent = match (member, lexical) {
            (true, _) => parent,
            (false, Lexical::Owned(row)) => self.output.symbols.get(row),
            (false, Lexical::Module) => None,
            // The enclosing scope has no row. A module-level row would be false.
            (false, Lexical::Local) => return Ok(None),
        };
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

/// The rows that hold members and the `let` functions of one file.
#[derive(Default)]
struct Holders {
    /// A class, or a variable that holds an object literal, by the node that lists the members.
    members: HashMap<P<Node>, usize>,
    /// A `let` function is a target only when its file never writes the binding.
    lets: Vec<(P<Node>, Place)>,
    written: HashSet<P<Symbol>>,
}

impl Holders {
    fn hold(&mut self, node: P<Node>, row: usize) {
        match node.kind() {
            Kind::ClassDeclaration => {
                self.members.insert(node, row);
            }
            Kind::VariableDeclaration => {
                if let Some(literal) = node
                    .initializer()
                    .filter(|n| n.kind() == Kind::ObjectLiteralExpression)
                {
                    self.members.insert(literal, row);
                }
            }
            _ => {}
        }
    }

    fn anchor(
        &mut self,
        anchors: &mut HashMap<P<Node>, Place>,
        node: P<Node>,
        (source, at): (P<Node>, &Place),
        file: P<tsrs_ast::SourceFile>,
        index: bool,
    ) {
        if !index || !tsrs_ast::is_function_like_declaration(node) || tsrs_ast::is_accessor(node) {
            return;
        }
        // Two such objects can have one type, and the compiler then names only one method (AD-4403).
        if unheld_method(source, &self.members) {
            return;
        }
        if source.kind() != Kind::VariableDeclaration || is_const(source) {
            anchors.insert(source, at.clone());
        } else if tsrs_ast::is_external_module(file) && !in_namespace(source) {
            // A script file declares a global and a namespace declares a property. Another file can
            // write either one.
            self.lets.push((source, at.clone()));
        }
    }

    fn note_write(&mut self, checker: &mut tsrs_checker::Checker, node: P<Node>) {
        if node.kind() != Kind::Identifier || !tsrs_ast::is_write_access(outer_expression(node)) {
            return;
        }
        // The name of a shorthand property binds the property, not the variable that it writes.
        let symbol = match node.parent() {
            Some(parent) if parent.kind() == Kind::ShorthandPropertyAssignment => {
                checker.get_shorthand_assignment_value_symbol(Some(parent))
            }
            _ => checker.get_symbol_at_location_exported(node),
        };
        self.written.extend(symbol);
    }

    fn anchor_unwritten(
        self,
        checker: &mut tsrs_checker::Checker,
        anchors: &mut HashMap<P<Node>, Place>,
    ) {
        for (source, at) in self.lets {
            let symbol = source
                .name()
                .and_then(|name| checker.get_symbol_at_location_exported(name));
            // A `var` can be declared again, and each declaration then writes the binding.
            if symbol.is_some_and(|symbol| {
                symbol.declarations().len() == 1 && !self.written.contains(&symbol)
            }) {
                anchors.insert(source, at);
            }
        }
    }
}

/// The operand that a write goes through: `(f as T) = g` and `f! = g` write `f`.
fn outer_expression(mut node: P<Node>) -> P<Node> {
    while let Some(parent) = node.parent().filter(|p| {
        matches!(
            p.kind(),
            Kind::ParenthesizedExpression
                | Kind::AsExpression
                | Kind::NonNullExpression
                | Kind::TypeAssertionExpression
                | Kind::SatisfiesExpression
        )
    }) {
        node = parent;
    }
    node
}

fn in_namespace(node: P<Node>) -> bool {
    std::iter::successors(node.parent(), |n| n.parent())
        .any(|n| n.kind() == Kind::ModuleDeclaration)
}

/// The scope that holds a declaration.
#[derive(Clone, Copy)]
enum Lexical {
    Module,
    Owned(usize),
    Local,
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

/// A method of an object literal that no published variable holds.
fn unheld_method(node: P<Node>, holders: &HashMap<P<Node>, usize>) -> bool {
    node.kind() == Kind::MethodDeclaration
        && node.parent().is_some_and(|parent| {
            parent.kind() == Kind::ObjectLiteralExpression && !holders.contains_key(&parent)
        })
}

fn child_scope(
    node: P<Node>,
    child: P<Node>,
    (caller, outer): (Option<calls::Caller>, Option<calls::Caller>),
    owner: Option<usize>,
    class: Option<usize>,
) -> Option<calls::Caller> {
    if child.kind() == Kind::Decorator {
        return outer;
    }
    if tsrs_ast::is_function_like(node) && node.name() != Some(child) {
        return owner.map(calls::Caller::Definition);
    }
    if node.kind() == Kind::PropertyDeclaration
        && node.initializer() == Some(child)
        && !node
            .modifier_flags()
            .contains(tsrs_ast::ModifierFlags::Static)
    {
        return class.map(calls::Caller::Definition);
    }
    caller
}
