// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reading of one module for its declarations (AD-518): the evidence of a node, and the text
//! of an annotation or a default.
//!
//! A signature keeps each readable position even if another expression cannot be
//! rendered consistently on all supported Python versions.

use crate::module::builtin_roles::{self, Role};
use ruff_python_ast::{Expr, ExprCall};
use ruff_text_size::Ranged;

use archkeel_facts::data::Declared;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::vocab::Area;
use archkeel_facts::{Record, SymbolFact};

use crate::declare::{definition_id, visibility};
use crate::module::definition::Def;
use crate::module::{EvidenceMap, Module};
use crate::survey::binders::Binders;
use crate::survey::class_writes::ClassWrites;

/// An expression whose text this reader does not write.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Unwritable;

pub(super) struct Reader<'m, 'e> {
    pub module: &'m Module,
    pub evidence_map: &'e mut EvidenceMap,
    /// The builtin type names that the module binds somewhere: their text names something else.
    pub shadowed: Vec<&'static str>,
    /// When a class annotation reads the class namespace late: the stores that can give a class
    /// a name after its statement (#1714, AD-802).
    pub writes: Option<&'m ClassWrites>,
}

impl Reader<'_, '_> {
    /// The builtin names that `binders` shows bound in the module.
    pub(super) fn shadowed(binders: &Binders) -> Vec<&'static str> {
        let hidden = |name: &&'static str| !binders.builtin_visible(name);
        builtin_roles::named(Role::ANNOTATION)
            .filter(hidden)
            .collect()
    }
}

impl Reader<'_, '_> {
    pub(super) fn call_expression(&self, call: &ExprCall) -> String {
        self.text(Some(&call.func))
            .ok()
            .flatten()
            .unwrap_or_else(|| "<call>".to_owned())
    }

    /// The text of an optional expression.
    pub(super) fn text(&self, expr: Option<&Expr>) -> Result<Option<String>, Unwritable> {
        expr.map(|expr| plain(expr, &self.shadowed)).transpose()
    }

    /// The plain text, or the `ast.unparse` text when every supported Python writes the same one.
    pub(super) fn written_text(&self, expr: Option<&Expr>) -> Result<Option<String>, Unwritable> {
        self.text(expr).or_else(|_| {
            use archkeel_facts::pyminor::PyMinor::{Py311, Py312, Py313, Py314};
            let expr = expr.ok_or(Unwritable)?;
            let source = self.module.text();
            let mut texts = [Py311, Py312, Py313, Py314]
                .into_iter()
                .map(|minor| crate::unparse::unparse(expr, minor, source).map_err(|_| Unwritable));
            let first = texts.next().ok_or(Unwritable)??;
            if texts.all(|text| text.is_ok_and(|text| text == first)) {
                Ok(Some(first))
            } else {
                Err(Unwritable)
            }
        })
    }

    /// `add_evidence`.
    pub(super) fn evidence(&mut self, node: &impl Ranged) -> String {
        self.module.evidence(self.evidence_map, node)
    }

    pub(super) fn record(
        &mut self,
        def: Def<'_>,
        (holder, name): (&str, &str),
        fact: SymbolFact,
    ) -> Record<SymbolFact> {
        let module = self.module;
        let qualname = format!("{holder}.{name}");
        let range = def.range(module.text());
        let evidence = self.evidence(&range);
        let mut subjects = vec![qualname.clone(), module.name.clone()];
        subjects.sort();
        Record::fact(
            FactId::new(definition_id(module, def, &qualname)),
            Area::RepositoryTopology,
            name.to_owned(),
            subjects,
            vec![EvidenceId::new(evidence)],
            fact,
        )
    }
}

fn plain(expr: &Expr, shadowed: &[&str]) -> Result<String, Unwritable> {
    match expr {
        Expr::Name(node) if shadowed.contains(&node.id.as_str()) => Err(Unwritable),
        Expr::Name(node) => Ok(node.id.to_string()),
        Expr::Attribute(node) => Ok(format!(
            "{}.{}",
            plain(&node.value, shadowed)?,
            node.attr.as_str()
        )),
        Expr::Call(node)
            if node.arguments.args.is_empty() && node.arguments.keywords.is_empty() =>
        {
            Ok(format!("{}()", plain(&node.func, shadowed)?))
        }
        Expr::NoneLiteral(_) => Ok("None".to_owned()),
        Expr::BooleanLiteral(node) => Ok(if node.value { "True" } else { "False" }.to_owned()),
        _ => Err(Unwritable),
    }
}

/// The header of a declaration of `module`: `(name, holder)` give its qualified name, and the
/// visibility is what the name reads (AD-518).
pub(super) fn header(
    module: &Module,
    (name, holder): (&str, &str),
    parent: Option<(&str, &str)>,
) -> Declared {
    Declared {
        module: ModuleName::new(&module.name),
        package: PackageName::new(&module.package),
        name: name.to_owned(),
        qualified_name: format!("{holder}.{name}"),
        parent: parent.map(|(qualname, _)| qualname.to_owned()),
        lexical_parent_id: parent.map(|(_, id)| FactId::new(id)),
        unique: true,
        visibility: visibility(name),
    }
}
