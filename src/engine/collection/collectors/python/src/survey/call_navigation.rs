// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source navigation can match a written name even when mutation prevents a runtime proof.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{SourceCallCandidate, Target};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::{vocab::Status, CallFact, FactData, ImportFact, Record, SymbolFact};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{
    Expr, ExprAttribute, ExprCall, Identifier, Stmt, StmtClassDef, StmtFunctionDef,
};
use ruff_text_size::Ranged;

#[path = "navigation_exports.rs"]
mod exports;

use super::binders::Binders;
use super::bound::Bound;
use super::declared::scope::{self, Uses};
use crate::module::{EvidenceMap, Module};

use exports::Declarations;

fn receiver(node: &StmtFunctionDef) -> Option<&str> {
    let first = node
        .parameters
        .posonlyargs
        .iter()
        .chain(&node.parameters.args)
        .next()?;
    let name = first.parameter.name.as_str();
    let instance_method = node.decorator_list.is_empty()
        && !matches!(
            node.name.as_str(),
            "__init_subclass__" | "__class_getitem__" | "__new__"
        )
        && !Bound::of(&node.body).names().contains(name);
    instance_method.then_some(name)
}

#[expect(
    clippy::too_many_lines,
    reason = "candidate collection and its call-witness filter share one source walk"
)]
pub(super) fn collect(
    (modules, binders): (&[Module], &[Binders]),
    imports: &[Record<ImportFact>],
    (targets, ambiguous): (&[Target], &HashSet<String>),
    index: &super::declared::found::CallIndex<'_>,
    code_index: bool,
    symbols: &[Record<SymbolFact>],
    evidence: &mut EvidenceMap,
) -> (Vec<SourceCallCandidate>, bool) {
    let sites = index.sites;
    let definition_ids: HashMap<_, _> = symbols
        .iter()
        .filter(|row| {
            matches!(
                row.payload(),
                SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_)
            )
        })
        .filter_map(|row| Some((row.payload().fields().qualified_name?, row.fact_id())))
        .collect();
    let mut definitions = Declarations::new();
    let mut visible: HashMap<&str, _> = HashMap::new();
    for (module, binders) in modules.iter().zip(binders) {
        let unique = binders.unique();
        let bound = Bound::of(&module.tree.body);
        for stmt in &module.tree.body {
            let name = match stmt {
                Stmt::FunctionDef(node) => &node.name,
                Stmt::ClassDef(node) => &node.name,
                _ => continue,
            };
            if bound.sole(name.as_ref(), stmt.start()) {
                definitions.insert((&module.name, name.as_ref()), (module, name));
            }
        }
        visible.insert(&module.name, unique);
    }
    let local: HashMap<_, _> = targets
        .iter()
        .filter_map(|target| match target {
            Target::Local {
                import_id, module, ..
            } => Some((import_id, module)),
            _ => None,
        })
        .collect();
    let exports =
        code_index.then(|| exports::Index::collect(modules, binders, imports, &local, ambiguous));
    let mut bindings = Bindings::new();
    let mut attributes = Attributes::new();
    for item in imports {
        let ImportFact::Import(data) = item.payload() else {
            continue;
        };
        let Some(symbol) = data.symbol.as_deref() else {
            continue;
        };
        if data.under_type_checking
            || local.get(item.fact_id()) != Some(&&data.target_module)
            || ambiguous.contains(FactId::as_str(item.fact_id()))
        {
            continue;
        }
        let source = ModuleName::as_str(&data.source_module);
        let provider = ModuleName::as_str(&data.target_module);
        if let Some(bound) = data.binding.as_deref() {
            if data.module_level_import
                && visible
                    .get(source)
                    .is_some_and(|names| names.contains(bound))
            {
                bindings.insert((source, bound), (provider, symbol, item.fact_id().clone()));
            }
        } else if let Some(site) = item.evidence_ids.first() {
            // The import collector already resolved this written attribute through its scope.
            attributes.insert(
                (EvidenceId::as_str(site), symbol),
                (provider, item.fact_id().clone()),
            );
        }
    }
    let mut candidates = Vec::new();
    let mut complete = true;
    for module in modules {
        let first = candidates.len();
        let (shadowed, measured) = shadowed_sites(module, &definitions);
        complete &= measured;
        let mut walk = Calls {
            module,
            exports: exports.as_ref(),
            index,
            definitions: &definitions,
            imports: &bindings,
            attributes: &attributes,
            shadowed: &shadowed,
            definition_ids: &definition_ids,
            complete: &mut complete,
            evidence,
            candidates: &mut candidates,
        };
        walk.names();
        if let Some(index) = &exports {
            walk.instances(index, first);
        }
        for statement in &module.tree.body {
            let Stmt::ClassDef(class) = statement else {
                continue;
            };
            if definitions.contains_key(&(&module.name, class.name.as_ref())) {
                walk.methods(class);
            }
        }
    }
    let direct: HashSet<_> = sites.direct.iter().map(|(site, _, _)| site).collect();
    let proven: HashSet<_> = sites
        .calls
        .iter()
        .filter_map(|record| {
            if !direct.contains(record.fact_id()) {
                return None;
            }
            let CallFact::Calls(data) = record.payload() else {
                return None;
            };
            let [target] = &data.targets[..] else {
                return None;
            };
            (data.status == Status::Resolved).then_some((record.evidence_ids.first()?, target))
        })
        .collect();
    candidates.retain(|c| !proven.contains(&(&c.call_evidence, &c.target)));
    (candidates, complete)
}

fn shadowed_sites(module: &Module, definitions: &Declarations<'_>) -> (HashSet<String>, bool) {
    let functions = module.tree.body.iter().flat_map(|stmt| match stmt {
        Stmt::FunctionDef(node) => vec![node],
        Stmt::ClassDef(class) => class
            .body
            .iter()
            .filter_map(|stmt| match stmt {
                Stmt::FunctionDef(node) => Some(node),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    });
    let (mut sites, mut complete) = (HashSet::new(), true);
    for function in functions {
        let mut hidden = Bound::of(&function.body).names();
        hidden.extend(scope::parameters(function));
        for (call, _) in Uses::of(function).calls {
            let Expr::Name(name) = &*call.func else {
                continue;
            };
            if hidden.contains(name.id.as_str()) {
                sites.insert(module.evidence_id(call));
                complete &= !definitions.contains_key(&(&module.name, name.id.as_str()));
            }
        }
    }
    (sites, complete)
}

type Bindings<'m> = HashMap<(&'m str, &'m str), (&'m str, &'m str, FactId)>;
type Attributes<'m> = HashMap<(&'m str, &'m str), (&'m str, FactId)>;

struct Calls<'m, 'a> {
    module: &'m Module,
    exports: Option<&'a exports::Index<'m>>,
    index: &'a super::declared::found::CallIndex<'a>,
    definitions: &'a Declarations<'m>,
    imports: &'a Bindings<'m>,
    attributes: &'a Attributes<'m>,
    shadowed: &'a HashSet<String>,
    definition_ids: &'a HashMap<&'a str, &'a FactId>,
    complete: &'a mut bool,
    evidence: &'a mut EvidenceMap,
    candidates: &'a mut Vec<SourceCallCandidate>,
}

impl<'m> Calls<'m, '_> {
    fn names(&mut self) {
        any_over_body(&self.module.tree.body, |expr| {
            let Expr::Call(call) = expr else { return false };
            match &*call.func {
                Expr::Name(name) => self.name(call, name),
                Expr::Attribute(attribute) => self.attribute(call, attribute),
                _ => {}
            }
            false
        });
    }

    fn name(&mut self, call: &ExprCall, node: &ruff_python_ast::ExprName) {
        if self.shadowed.contains(&self.module.evidence_id(call)) {
            return;
        }
        let name: &str = &node.id;
        if name.starts_with("__") && !name.ends_with("__") {
            return;
        }
        let own: (&str, &str) = (&self.module.name, name);
        let (provider, symbol, binding) = self.imports.get(&own).map_or(
            (own.0, own.1, NavigationBinding::Module),
            |(provider, symbol, id)| {
                (
                    *provider,
                    *symbol,
                    NavigationBinding::Import {
                        import_id: id.clone(),
                    },
                )
            },
        );
        self.definition(call, name, provider, symbol, binding);
    }

    fn attribute(&mut self, call: &ExprCall, node: &ExprAttribute) {
        let site = self.module.evidence_id(node);
        let symbol = Identifier::as_str(&node.attr);
        if let (Some((provider, id)), Some(expression)) = (
            self.attributes.get(&(site.as_str(), symbol)),
            self.module.source_of(node),
        ) {
            self.definition(
                call,
                expression,
                provider,
                symbol,
                NavigationBinding::Import {
                    import_id: id.clone(),
                },
            );
        }
    }

    fn definition(
        &mut self,
        call: &ExprCall,
        expression: &str,
        provider: &str,
        symbol: &str,
        binding: NavigationBinding,
    ) {
        let (provider, binding) = match (self.exports, binding) {
            (Some(index), NavigationBinding::Import { import_id }) => {
                let Some(route) = index.route(provider, symbol, import_id) else {
                    return;
                };
                route
            }
            (_, binding) => (provider, binding),
        };
        let Some(&(target_module, declaration)) = self.definitions.get(&(provider, symbol)) else {
            return;
        };
        self.emit(
            call,
            expression.to_owned(),
            target_module,
            format!("{provider}.{symbol}"),
            declaration,
            binding,
        );
    }

    fn methods(&mut self, class: &StmtClassDef) {
        if !matches!(&class.decorator_list[..], [])
            || class
                .arguments
                .as_ref()
                .is_some_and(|args| !matches!(&args.keywords[..], []))
        {
            return;
        }
        let bound = Bound::of(&class.body);
        let methods: HashMap<&str, _> = class
            .body
            .iter()
            .filter_map(|stmt| match stmt {
                Stmt::FunctionDef(method)
                    if matches!(&method.decorator_list[..], [])
                        && bound.sole(method.name.as_ref(), method.start()) =>
                {
                    Some((method.name.as_ref(), method))
                }
                _ => None,
            })
            .collect();
        // Walk in source order even when method lookup uses a hash table.
        for stmt in &class.body {
            let Stmt::FunctionDef(method) = stmt else {
                continue;
            };
            if !methods.contains_key(method.name.as_ref()) {
                continue;
            }
            let Some(receiver) = receiver(method) else {
                continue;
            };
            self.method_calls(class, receiver, Uses::of(method), &methods);
        }
    }

    fn method_calls(
        &mut self,
        class: &StmtClassDef,
        receiver: &str,
        uses: Uses<'_>,
        methods: &HashMap<&str, &ruff_python_ast::StmtFunctionDef>,
    ) {
        for (call, dead) in uses.calls {
            let Expr::Attribute(attr) = &*call.func else {
                continue;
            };
            if dead || !matches!(&*attr.value, Expr::Name(name) if name.id == receiver) {
                continue;
            }
            let Some(target) = methods.get(attr.attr.as_ref()) else {
                continue;
            };
            let expression = format!("{receiver}.{}", attr.attr);
            let qualified = format!("{}.{}.{}", self.module.name, class.name, target.name);
            let Some(class_id) = self
                .definition_ids
                .get(format!("{}.{}", self.module.name, class.name).as_str())
            else {
                *self.complete = false;
                continue;
            };
            self.emit(
                call,
                expression,
                self.module,
                qualified,
                &target.name,
                NavigationBinding::Receiver {
                    class_id: (*class_id).clone(),
                },
            );
        }
    }

    // Only the next statement may use this result. A later call can see a replaced receiver.
    fn instances(&mut self, exports: &exports::Index<'m>, first: usize) {
        let constructors: HashMap<_, _> = self.candidates[first..]
            .iter()
            .enumerate()
            .filter(|(_, c)| exports.has_class(&c.target))
            .map(|(i, c)| (c.call_evidence.as_str().to_owned(), first + i))
            .collect();
        if constructors.is_empty() {
            return;
        }
        for stmt in &self.module.tree.body {
            let Stmt::FunctionDef(f) = stmt else { continue };
            self.instance_calls(f, exports, &constructors);
        }
    }

    fn instance_calls(
        &mut self,
        f: &StmtFunctionDef,
        exports: &exports::Index<'m>,
        constructors: &HashMap<String, usize>,
    ) {
        let bound = Bound::of(&f.body);
        let params = scope::parameters(f);
        for pair in f.body.windows(2) {
            let Some(exports::Instance { ctor, call, attr }) =
                exports::instance(pair, &bound, &params)
            else {
                continue;
            };
            let Some(&index) = constructors.get(&self.module.evidence_id(ctor)) else {
                continue;
            };
            let origin = &self.candidates[index];
            let Some((provider, owner, method)) =
                exports.method(&origin.target, attr.attr.as_str(), self.definitions)
            else {
                continue;
            };
            let Some(text) = self.module.source_of(attr) else {
                continue;
            };
            let binding = NavigationBinding::Constructed {
                constructor_id: origin.call_id.clone(),
                class_id: origin.declaration_id.clone(),
            };
            self.emit(
                call,
                text.to_owned(),
                provider,
                format!("{owner}.{}", method.name),
                &method.name,
                binding,
            );
        }
    }

    fn emit(
        &mut self,
        call: &ExprCall,
        expression: String,
        target_module: &Module,
        target: String,
        declaration: &Identifier,
        binding: NavigationBinding,
    ) {
        let call_evidence = EvidenceId::new(self.module.evidence(self.evidence, call));
        if self.index.sites.dead.contains(call_evidence.as_str()) {
            return;
        }
        let (Some(record), Some(declaration_id)) = (
            self.index
                .by_evidence
                .get(call_evidence.as_str())
                .filter(|row| {
                    // Nested calls can share a start column and end line.
                    matches!(row.payload(), CallFact::Calls(data) if data.expression == expression)
                }),
            self.definition_ids.get(target.as_str()),
        ) else {
            *self.complete = false;
            return;
        };
        self.candidates.push(SourceCallCandidate {
            source_module: self.module.name.clone(),
            target_module: target_module.name.clone(),
            target,
            expression,
            call_evidence,
            declaration_evidence: EvidenceId::new(
                target_module.evidence(self.evidence, declaration),
            ),
            call_id: record.fact_id().clone(),
            declaration_id: (*declaration_id).clone(),
            binding,
            trust: NavigationTrust::Linked,
        });
    }
}

#[cfg(test)]
#[path = "../../tests/unit/survey/call_navigation_tests.rs"]
mod tests;
