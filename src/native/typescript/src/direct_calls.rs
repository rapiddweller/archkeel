// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Calls in ESM files whose bodies establish a stable lexical binding.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallData, CallableData};
use archkeel_facts::envelope::{DirectCall, Evidence, FileFact, Target};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::FactId;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, ImportFact, Record, SymbolFact};
use tree_sitter::Node;

use crate::collected::ImportRecord;
use crate::import_bindings::ImportBinding;
use crate::source::{Source, Span};
use crate::tree::nodes::{children, named_children};

pub(super) struct Site {
    pub(super) name: String,
    pub(super) span: Span,
}

pub(super) struct Body {
    pub(super) name: String,
    pub(super) exported: bool,
    pub(super) test: bool,
    pub(super) sites: Vec<Site>,
}

pub(crate) struct Module {
    pub(super) bodies: Vec<Body>,
    pub(super) immutable_only: bool,
}

fn ascii_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
}

fn literal(node: Node<'_>) -> bool {
    matches!(node.kind(), "number" | "string" | "true" | "false" | "null")
}

fn expression(node: Node<'_>, source: &Source<'_>) -> Option<Option<Site>> {
    if literal(node) {
        return Some(None);
    }
    if node.kind() != "call_expression"
        || children(node)
            .iter()
            .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    let callee = node.child_by_field_name("function")?;
    let name = source.text(callee);
    if callee.kind() != "identifier" || !ascii_name(&name) || name == "eval" {
        return None;
    }
    let arguments = node.child_by_field_name("arguments")?;
    if arguments.kind() != "arguments"
        || !named_children(arguments)
            .into_iter()
            .all(|child| child.kind() == "comment" || literal(child))
    {
        return None;
    }
    Some(Some(Site {
        name,
        span: source.span(node, None),
    }))
}

fn meaningful(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    named_children(node)
        .into_iter()
        .filter(|child| child.kind() != "comment")
}

fn body(node: Node<'_>, source: &Source<'_>) -> Option<Vec<Site>> {
    let params = node.child_by_field_name("parameters")?;
    if meaningful(params).next().is_some()
        || node.child_by_field_name("name").is_some() && node.kind() == "function_expression"
    {
        return None;
    }
    let block = node.child_by_field_name("body")?;
    if block.kind() != "statement_block" {
        return Some(expression(block, source)?.into_iter().collect());
    }
    let mut sites = Vec::new();
    let mut statements = meaningful(block).peekable();
    while let Some(statement) = statements.next() {
        let expressions: Vec<_> = meaningful(statement).collect();
        match (statement.kind(), expressions.as_slice()) {
            ("expression_statement", [value]) => sites.extend(expression(*value, source)?),
            ("return_statement", [value]) if statements.peek().is_none() => {
                sites.extend(expression(*value, source)?);
            }
            ("return_statement", []) if statements.peek().is_none() => {}
            _ => return None,
        }
    }
    Some(sites)
}

pub(crate) fn read(
    root: Node<'_>,
    source: &Source<'_>,
    registrations: &crate::test_callbacks::Registrations<'_>,
    bindings: &mut [ImportBinding],
) -> Option<Module> {
    let mut seen: HashSet<_> = HashSet::new();
    for binding in bindings.iter() {
        if !ascii_name(&binding.local) || !seen.insert(binding.local.clone()) {
            return None;
        }
    }
    let mut module = Module {
        bodies: Vec::new(),
        immutable_only: false,
    };
    let mut esm = false;
    for statement in meaningful(root) {
        let exported = statement.kind() == "export_statement";
        let node = match statement.kind() {
            "import_statement" if statement.child_by_field_name("source").is_some() => {
                esm = true;
                continue;
            }
            "export_statement" => {
                if children(statement)
                    .iter()
                    .any(|child| child.kind() == "default")
                {
                    return None;
                }
                esm = true;
                statement.child_by_field_name("declaration")?
            }
            "expression_statement" => {
                let (callback, closure) = registrations.get(&statement.start_byte())?;
                module.bodies.push(Body {
                    name: callback.name.clone(),
                    exported: false,
                    test: true,
                    sites: body(*closure, source)?,
                });
                continue;
            }
            _ => statement,
        };
        if node.kind() != "function_declaration" {
            return None;
        }
        let name = source.text(node.child_by_field_name("name")?);
        if !ascii_name(&name) || !seen.insert(name.clone()) {
            return None;
        }
        module.bodies.push(Body {
            name,
            exported,
            test: false,
            sites: body(node, source)?,
        });
    }
    if !esm {
        return None;
    }
    for binding in bindings {
        binding.source_unique = !binding.namespace && !binding.type_only;
    }
    Some(module)
}

type Definition<'a> = (&'a FactId, &'a CallableData);
type Symbols<'a> = HashMap<(&'a str, &'a str), Definition<'a>>;
type Modules<'a> = HashMap<&'a str, (&'a str, &'a Module)>;
type Imports<'a> = HashMap<(&'a str, &'a str), (Definition<'a>, &'a FactId)>;

pub(crate) fn finish<'a>(
    files: &[FileFact],
    symbols: &[Record<SymbolFact>],
    module_for: impl Fn(&str) -> Option<&'a Module>,
    import_targets: &[Target],
    import_records: &[ImportRecord],
    evidence: &mut Vec<Evidence>,
) -> (Vec<Record<CallFact>>, Vec<DirectCall>) {
    let index: Symbols<'_> = symbols
        .iter()
        .filter_map(|row| match &row.data {
            SymbolFact::Function(data)
                if data.source_binding_unique == Some(true) && data.lexical_parent_id.is_none() =>
            {
                Some(((data.module.as_str(), data.name.as_str()), (&row.id, data)))
            }
            _ => None,
        })
        .collect();
    let modules: Modules<'_> = files
        .iter()
        .filter_map(|file| {
            let shape = module_for(&file.rel_path)?;
            let module = file.module.as_str();
            // The import resolver must have identified every top-level test registration.
            let mut titles = HashSet::new();
            shape
                .bodies
                .iter()
                .filter(|body| body.test)
                .all(|body| {
                    titles.insert(body.name.as_str())
                        && index
                            .get(&(module, body.name.as_str()))
                            .is_some_and(|(_, data)| data.is_test == Some(true))
                })
                .then_some((module, (file.rel_path.as_str(), shape)))
        })
        .collect();
    let imports = proven_imports(&modules, &index, import_targets, import_records);
    let mut calls = Vec::new();
    let mut links = Vec::new();
    let mut places = Vec::new();
    for file in files {
        let module = file.module.as_str();
        let Some((_, shape)) = modules.get(module) else {
            continue;
        };
        for body in &shape.bodies {
            let Some(&caller) = index.get(&(module, body.name.as_str())) else {
                continue;
            };
            for site in &body.sites {
                let key = (module, site.name.as_str());
                let (record, link, place) =
                    record_call(file, caller, site, target(key, &index, &imports, shape));
                calls.push(record);
                links.extend(link);
                places.push(place);
            }
        }
    }
    calls.sort_by(|left, right| left.id.cmp(&right.id));
    links.sort_by(|left, right| left.0.cmp(&right.0));
    let mut seen: HashSet<_> = evidence.iter().map(|item| item.id.clone()).collect();
    evidence.extend(
        places
            .into_iter()
            .filter(|place| seen.insert(place.id.clone())),
    );
    evidence.sort_by(|left, right| left.id.cmp(&right.id));
    (calls, links)
}

fn proven_imports<'a>(
    modules: &Modules<'a>,
    index: &Symbols<'a>,
    targets: &'a [Target],
    imports: &'a [ImportRecord],
) -> Imports<'a> {
    let local: HashMap<_, _> = targets
        .iter()
        .filter_map(|target| match target {
            Target::Local {
                import_id,
                file,
                runtime_file: Some(runtime),
                ..
            } if file == runtime => Some((import_id, file.as_str())),
            _ => None,
        })
        .collect();
    let exported: HashSet<_> = modules
        .iter()
        .flat_map(|(&module, (_, shape))| {
            shape
                .bodies
                .iter()
                .filter(|body| body.exported)
                .map(move |body| (module, body.name.as_str()))
        })
        .collect();
    imports
        .iter()
        .filter_map(|row| {
            let ImportFact::Import(data) = &row.data else {
                return None;
            };
            let [source, target, symbol, binding] = data.direct_symbol_route()?;
            let path = local.get(&row.id)?;
            let (actual, _) = modules.get(target)?;
            if path != actual || !exported.contains(&(target, symbol)) {
                return None;
            }
            let provider = index.get(&(target, symbol))?;
            Some(((source, binding), (*provider, &row.id)))
        })
        .collect()
}

fn target<'a>(
    key: (&str, &str),
    index: &Symbols<'a>,
    imports: &Imports<'a>,
    module: &Module,
) -> Option<(Definition<'a>, Option<&'a FactId>)> {
    let local = !module.immutable_only
        || module
            .bodies
            .iter()
            .any(|body| !body.test && body.name == key.1);
    local
        .then(|| index.get(&key))
        .flatten()
        .filter(|(_, data)| data.is_test != Some(true))
        .map(|&definition| (definition, None))
        .or_else(|| {
            imports
                .get(&key)
                .map(|&(definition, import)| (definition, Some(import)))
        })
}

fn record_call(
    file: &FileFact,
    (caller, scope): Definition<'_>,
    site: &Site,
    target: Option<(Definition<'_>, Option<&FactId>)>,
) -> (Record<CallFact>, Option<DirectCall>, Evidence) {
    let targets = target
        .iter()
        .map(|((_, data), _)| data.qualified_name.clone())
        .collect();
    let status = if target.is_some() {
        Status::Resolved
    } else {
        Status::Unknown
    };
    let mut data = CallData::new(
        site.name.clone(),
        (file.module.clone(), scope.qualified_name.clone()),
        status,
        targets,
    );
    data.source_definition_id = Nullable::Value(caller.clone());
    let site_id = FactId::new(stable_id(
        "TSCALL",
        &[
            Part::Text(caller.as_str()),
            Part::Number(site.span.line),
            Part::Number(site.span.column),
        ],
    ));
    let place = Evidence::at(
        &file.rel_path,
        site.span.line,
        site.span.end_line,
        site.span.column,
        &site.span.excerpt,
    );
    let link = target
        .map(|((definition, _), import)| (site_id.clone(), definition.clone(), import.cloned()));
    let record = Record {
        id: site_id,
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: format!("{}()", site.name),
        subjects: vec![scope.qualified_name.clone()],
        evidence_ids: vec![place.id.clone()],
        fact_ids: Vec::new(),
        data: CallFact::Calls(data),
    };
    (record, link, place)
}

#[cfg(test)]
#[path = "direct_calls_tests.rs"]
mod tests;
