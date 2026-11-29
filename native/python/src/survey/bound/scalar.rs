// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Observe scalar candidates and the operations that can change their bindings (AD-1730).

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::TrojanHorseForm;
use archkeel_facts::envelope::{
    ScalarBinding, ScalarCandidate, ScalarEvidenceV1, ScalarKind, ScalarObstacle, Target,
};
use archkeel_facts::{GapFact, ImportFact, Record};
use ruff_python_ast::{Expr, Number, Stmt, StmtFunctionDef};
use ruff_text_size::Ranged;

use super::Bound;
use crate::module::{import_bindings, plain_name, Module};

pub(in crate::survey) fn observe(
    modules: &[Module],
    (imports, targets): (&[Record<ImportFact>], &[Target]),
    (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
    gaps: &[Record<GapFact>],
) -> ScalarEvidenceV1 {
    let mut found = ScalarEvidenceV1::default();
    let local: HashSet<_> = targets
        .iter()
        .filter(|target| matches!(target, Target::Local { .. }))
        .map(Target::import_id)
        .collect();
    let mut import_sites = HashMap::new();
    for import in imports {
        let local_target = local.contains(&import.id) && !ambiguous.contains(import.id.as_str());
        if sole.contains(import.id.as_str()) {
            found.sole_imports.insert(import.id.clone(), local_target);
        }
        if !local_target {
            continue;
        }
        let data = import.data.data();
        if data.binding.is_none() || !data.symbols_known {
            continue;
        }
        for id in &import.evidence_ids {
            *import_sites.entry(id.as_str()).or_insert(0) += 1;
        }
    }
    let exec_sites: HashSet<&str> = gaps
        .iter()
        .filter(|gap| match &gap.data {
            GapFact::SourceResolutionGap(data) => data
                .trojan_horse
                .as_ref()
                .is_some_and(|site| site.form == Some(TrojanHorseForm::Exec)),
            _ => false,
        })
        .flat_map(|gap| &gap.evidence_ids)
        .map(|id| id.as_str())
        .collect();
    for module in modules {
        let scan = Scan {
            module,
            bound: Bound::of(&module.tree.body),
            imports: &import_sites,
            exec: &exec_sites,
        };
        scan.observe(&mut found);
    }
    found
}

/// Each admitted syntactic operation has no runtime call, or has its own residual effect.
struct Scan<'a> {
    module: &'a Module,
    bound: Bound,
    imports: &'a HashMap<&'a str, usize>,
    exec: &'a HashSet<&'a str>,
}

impl Scan<'_> {
    fn observe(&self, found: &mut ScalarEvidenceV1) {
        if let Some(site) = self.bound.first_binding("__getattr__") {
            found
                .module_getattr
                .insert(self.module.name.clone(), self.at(&site));
        }
        for statement in &self.module.tree.body {
            if let Some(candidate) = self.candidate(statement) {
                found.candidates.push(candidate);
            }
            if let Some((obstacle, site)) = self.obstacle(statement) {
                found.obstacles.push((obstacle, self.at(site)));
            }
        }
    }

    fn at(&self, node: &impl Ranged) -> String {
        format!("{}:{}", self.module.rel, self.module.location(node).line)
    }

    fn candidate(&self, statement: &Stmt) -> Option<ScalarCandidate> {
        let (target, literal) = match statement {
            Stmt::Assign(node) => {
                let [target] = node.targets.as_slice() else {
                    return None;
                };
                (target, &*node.value)
            }
            Stmt::AnnAssign(node) => (&*node.target, node.value.as_deref()?),
            _ => return None,
        };
        let name = plain_name(target)?;
        if reserved(name) {
            return None;
        }
        let binding = if self.bound.sole(name, statement.start()) {
            ScalarBinding::Sole
        } else {
            ScalarBinding::NotSole
        };
        Some(ScalarCandidate {
            module: self.module.name.clone(),
            name: name.to_owned(),
            kind: literal_kind(literal)?,
            literal: self.module.source_of(literal)?.to_owned(),
            site: self.at(statement),
            binding: Some(binding),
        })
    }

    fn obstacle<'s>(&self, statement: &'s Stmt) -> Option<(ScalarObstacle, &'s Stmt)> {
        let result = match statement {
            Stmt::Pass(_) => None,
            Stmt::Import(_) | Stmt::ImportFrom(_) if self.local_import(statement) => None,
            Stmt::Assign(node) => {
                let target = node.targets.as_slice();
                assignment(target, Some(&node.value))
            }
            Stmt::AnnAssign(node) if atom(&node.annotation) => {
                assignment(std::slice::from_ref(&*node.target), node.value.as_deref())
            }
            Stmt::Delete(node) => {
                Some(mutation(node.targets.as_slice()).unwrap_or(ScalarObstacle::OpaqueCode))
            }
            Stmt::AugAssign(node) => Some(
                mutation(std::slice::from_ref(&*node.target)).unwrap_or(ScalarObstacle::OpaqueCode),
            ),
            Stmt::Expr(node) => self.expression(&node.value),
            Stmt::FunctionDef(node) if plain_function(node) => {
                return node.body.iter().find_map(|stmt| self.function_body(stmt));
            }
            _ => Some(ScalarObstacle::OpaqueCode),
        };
        result.map(|obstacle| (obstacle, statement))
    }

    fn local_import(&self, stmt: &Stmt) -> bool {
        let bindings = import_bindings(stmt);
        !bindings.is_empty()
            && bindings.iter().all(|name| !reserved(name))
            && self.imports.get(self.module.evidence_id(stmt).as_str()) == Some(&bindings.len())
    }

    fn expression(&self, expr: &Expr) -> Option<ScalarObstacle> {
        if atom(expr) {
            return None;
        }
        let Expr::Call(call) = expr else {
            return Some(ScalarObstacle::OpaqueCode);
        };
        let name = plain_name(&call.func);
        if matches!(name, Some("setattr" | "delattr")) {
            return Some(ScalarObstacle::AttributeWrite);
        }
        let args = call.arguments.args.as_slice();
        let plain_exec = name == Some("exec")
            && self.bound.unbound("exec")
            && call.arguments.keywords.is_empty()
            && matches!(args, [Expr::StringLiteral(_), Expr::Dict(namespace)] if namespace.items.is_empty());
        if plain_exec && self.exec.contains(self.module.evidence_id(expr).as_str()) {
            return None;
        }
        Some(ScalarObstacle::OpaqueCode)
    }

    fn function_body<'s>(&self, stmt: &'s Stmt) -> Option<(ScalarObstacle, &'s Stmt)> {
        match stmt {
            Stmt::Pass(_) => None,
            Stmt::Return(node) if node.value.as_deref().is_none_or(atom) => None,
            Stmt::Expr(node) if atom(&node.value) => None,
            Stmt::Assign(_) | Stmt::Delete(_) | Stmt::AugAssign(_) => self.obstacle(stmt),
            _ => Some((ScalarObstacle::OpaqueCode, stmt)),
        }
    }
}

fn reserved(name: &str) -> bool {
    name.starts_with("__") && name.ends_with("__") && name != "__all__"
}

fn literal_kind(expr: &Expr) -> Option<ScalarKind> {
    match expr {
        Expr::StringLiteral(_) => Some(ScalarKind::String),
        Expr::BytesLiteral(_) => Some(ScalarKind::Bytes),
        Expr::BooleanLiteral(_) => Some(ScalarKind::Boolean),
        Expr::NumberLiteral(node) => match node.value {
            Number::Int(_) => Some(ScalarKind::Integer),
            Number::Float(_) => Some(ScalarKind::Float),
            Number::Complex { .. } => None,
        },
        _ => None,
    }
}

fn atom(expr: &Expr) -> bool {
    literal_kind(expr).is_some() || matches!(expr, Expr::Name(_) | Expr::NoneLiteral(_))
}

fn literal_strings(expr: &Expr) -> bool {
    let items = match expr {
        Expr::List(node) => &node.elts,
        Expr::Tuple(node) => &node.elts,
        _ => return false,
    };
    items
        .iter()
        .all(|item| matches!(item, Expr::StringLiteral(_)))
}

fn assignment(targets: &[Expr], value: Option<&Expr>) -> Option<ScalarObstacle> {
    if let Some(kind) = mutation(targets) {
        return Some(kind);
    }
    let [target] = targets else {
        return Some(ScalarObstacle::OpaqueCode);
    };
    let Some(name) = plain_name(target).filter(|name| !reserved(name)) else {
        return Some(ScalarObstacle::OpaqueCode);
    };
    let harmless =
        value.is_none_or(|expr| atom(expr) || (name == "__all__" && literal_strings(expr)));
    (!harmless).then_some(ScalarObstacle::OpaqueCode)
}

fn mutation(targets: &[Expr]) -> Option<ScalarObstacle> {
    targets.iter().find_map(|target| match target {
        Expr::Attribute(_) => Some(ScalarObstacle::AttributeWrite),
        Expr::Subscript(node) if namespace(&node.value) => Some(ScalarObstacle::NamespaceWrite),
        _ => None,
    })
}

fn namespace(expr: &Expr) -> bool {
    match expr {
        Expr::Attribute(node) => node.attr.as_str() == "__dict__",
        Expr::Call(call) => plain_name(&call.func) == Some("vars"),
        _ => false,
    }
}

fn plain_function(node: &StmtFunctionDef) -> bool {
    let parameters = node.parameters.iter();
    !node.is_async
        && (!reserved(node.name.as_str()) || node.name.as_str() == "__getattr__")
        && node.decorator_list.is_empty()
        && node.type_params.is_none()
        && node.returns.as_deref().is_none_or(atom)
        && IntoIterator::into_iter(parameters)
            .all(|p| p.default().is_none_or(atom) && p.annotation().is_none_or(atom))
}
