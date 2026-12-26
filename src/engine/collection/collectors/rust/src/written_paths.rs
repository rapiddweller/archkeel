// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Which unconditional function a written call path names, from the syntax alone (AD-3425).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::ids::FactId;
use archkeel_facts::nested::CallOperation;
use archkeel_facts::SymbolFact;

use crate::builder::Builder;
use crate::definitions::{Call, Definition, Form, Owner};
use crate::resolve::{classify, Found, Named};
use crate::scan::{Site, Via};
use crate::symbols::{id, item_name};
use crate::tree::Module;
use crate::workspace::Workspace;

#[derive(Clone)]
pub(crate) struct Function<'a> {
    pub(crate) module: &'a Module,
    pub(crate) definition: &'a Definition,
    pub(crate) name: String,
}

impl Function<'_> {
    /// A production build does not have this function. Another item can have its name there.
    fn test_build_only(&self) -> bool {
        self.module.test_build || self.definition.test_build
    }
}

fn inherent_methods<'a>(module: &'a Module, call: &Call) -> Option<(Function<'a>, Function<'a>)> {
    let proof = call.self_method.as_ref()?;
    if module.gated || !module.scan.has_exact_item(&call.scope, &proof.type_name) {
        return None;
    }
    let mut types = module.scan.definitions.iter().filter(|definition| {
        definition.owner == Owner::Module
            && definition.scope == call.scope
            && definition.name == proof.type_name
            && matches!(definition.form, Form::Struct | Form::Enum | Form::Alias)
    });
    let ty = types.next()?;
    if types.next().is_some() || !matches!(ty.form, Form::Struct | Form::Enum) {
        return None;
    }
    let type_path = item_name(&module.module, ty);
    let definition = |site: &Site| {
        let def = module.scan.definitions.iter().find(|def| {
            def.form == Form::Function
                && def.receiver
                && def.scope == call.scope
                && def.site == *site
                && matches!(&def.owner, Owner::Impl(ty) if ty.local_name.as_ref() == Some(&proof.type_name))
        })?;
        Some(Function {
            module,
            definition: def,
            name: format!("{type_path}.{}", def.name),
        })
    };
    Some((definition(&proof.source)?, definition(&proof.target)?))
}

type Functions<'a> = BTreeMap<(usize, String, String), Function<'a>>;
type Uses<'a> = BTreeMap<(&'a [String], &'a str), Option<&'a [String]>>;

/// The unconditional functions of a scan that a written path can name.
pub(crate) struct WrittenPaths<'a> {
    functions: Functions<'a>,
    type_aliases: BTreeSet<(usize, String, String)>,
    module_counts: BTreeMap<&'a str, usize>,
    workspace: &'a Workspace,
}

/// The names that the calls of one module can use.
pub(crate) struct ModulePaths<'a> {
    pub(crate) module: &'a Module,
    paths: &'a WrittenPaths<'a>,
    uses: Uses<'a>,
    unique_root: bool,
}

/// Why the syntax of a call proves no target.
#[derive(Clone, Copy)]
pub(crate) enum Unproven {
    Syntax(&'static str),
    /// The path names a function that a production build does not have.
    TestBuildOnly,
}

impl Unproven {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::Syntax(reason) => reason,
            Self::TestBuildOnly => "Only the test build has the function that the path names",
        }
    }
}

/// What the syntax of one call proves about its two ends.
pub(crate) struct Resolution<'a> {
    pub(crate) owner: String,
    pub(crate) source: Option<Function<'a>>,
    pub(crate) target: Result<Function<'a>, Unproven>,
    pub(crate) operation: CallOperation,
}

impl<'a> WrittenPaths<'a> {
    pub(crate) fn of(&'a self, module: &'a Module) -> ModulePaths<'a> {
        ModulePaths {
            module,
            paths: self,
            uses: direct_uses(module),
            unique_root: self.module_counts.get(module.target.as_str()) == Some(&1),
        }
    }
}

impl<'a> ModulePaths<'a> {
    pub(crate) fn alias_call_name<'c>(&self, call: &'c Call) -> Option<&'c str> {
        let (name, prefix) = call.path.split_last()?;
        if prefix.is_empty() {
            return None;
        }
        let scope = qualified(&self.module.module, &call.scope);
        let path = rooted(&self.module.target, &scope, &call.path)
            .or_else(|| relative(self.module, &scope, call, &self.uses))?;
        let (holder, _) = path.rsplit_once('.')?;
        self.paths
            .type_aliases
            .contains(&key(self.module, holder.to_owned()))
            .then_some(name.as_str())
    }

    pub(crate) fn resolve(&self, call: &Call) -> Resolution<'a> {
        let module = self.module;
        let functions = &self.paths.functions;
        let scope = qualified(&module.module, &call.scope);
        if let Some((source, target)) = inherent_methods(module, call) {
            return Resolution {
                owner: source.name.clone(),
                source: Some(source),
                target: Ok(target),
                operation: CallOperation::SelfReceiver,
            };
        }
        let owner = call
            .owner
            .as_ref()
            .map(|(name, _)| format!("{scope}.{name}"));
        let source = owner
            .as_ref()
            .and_then(|name| functions.get(&key(module, name.clone())));
        let target = if call.self_method.is_some() {
            Err(Unproven::Syntax(
                "The inherent impl has no unique local nominal type",
            ))
        } else {
            let names = (functions, &self.uses, self.paths.workspace);
            target(module, call, (&scope, source), names).cloned()
        };
        Resolution {
            source: source.cloned(),
            owner: owner.unwrap_or(scope),
            target,
            operation: CallOperation::FunctionPath,
        }
    }

    /// The target that a direct-call witness can name: it is in the crate target of the call.
    pub(crate) fn witness<'r>(&self, found: &'r Resolution<'a>) -> Option<&'r Function<'a>> {
        found.target.as_ref().ok().filter(|target| {
            self.unique_root && target.module.crate_index == self.module.crate_index
        })
    }
}

impl Builder {
    pub(crate) fn written_paths<'a>(
        &self,
        workspace: &'a Workspace,
        modules: &'a [Module],
    ) -> WrittenPaths<'a> {
        let unique = self
            .symbols
            .iter()
            .filter_map(|symbol| match symbol.payload() {
                SymbolFact::Function(data) if data.source_binding_unique == Some(true) => {
                    Some(FactId::as_str(symbol.fact_id()))
                }
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let functions: Functions<'_> = modules
            .iter()
            .filter(|module| !module.gated)
            .flat_map(|module| functions_in(module, &unique))
            .collect();
        let mut module_counts = BTreeMap::new();
        let mut type_aliases = BTreeSet::new();
        for module in modules {
            *module_counts.entry(module.module.as_str()).or_insert(0) += 1;
            type_aliases.extend(
                module
                    .scan
                    .definitions
                    .iter()
                    .filter(|def| def.owner == Owner::Module && def.form == Form::Alias)
                    .map(|def| key(module, item_name(&module.module, def))),
            );
        }
        WrittenPaths {
            functions,
            type_aliases,
            module_counts,
            workspace,
        }
    }
}

fn functions_in<'m, 'a>(
    module: &'m Module,
    unique: &'a std::collections::BTreeSet<&str>,
) -> impl Iterator<Item = ((usize, String, String), Function<'m>)> + 'a
where
    'm: 'a,
{
    module
        .scan
        .definitions
        .iter()
        .filter_map(move |definition| {
            if definition.form != Form::Function
                || definition.owner != Owner::Module
                || !module
                    .scan
                    .has_function(&definition.scope, &definition.name)
            {
                return None;
            }
            let name = item_name(&module.module, definition);
            unique
                .contains(id(&module.module, &name, definition).as_str())
                .then(|| {
                    (
                        key(module, name.clone()),
                        Function {
                            module,
                            definition,
                            name,
                        },
                    )
                })
        })
}

fn key(module: &Module, name: String) -> (usize, String, String) {
    (module.crate_index, module.target.clone(), name)
}

pub(crate) fn qualified(base: &str, names: &[String]) -> String {
    names
        .iter()
        .fold(base.to_owned(), |base, name| format!("{base}.{name}"))
}

pub(crate) fn rooted(target: &str, scope: &str, path: &[String]) -> Option<String> {
    let (first, rest) = path.split_first()?;
    if rest.is_empty() {
        return None;
    }
    match first.as_str() {
        "crate" => Some(qualified(target, rest)),
        "self" => Some(qualified(scope, rest)),
        "super" => {
            let mut rest = path;
            let mut parent = scope;
            while let [name, remaining @ ..] = rest {
                if name != "super" {
                    return Some(qualified(parent, rest));
                }
                if parent == target {
                    return None;
                }
                parent = parent.rsplit_once('.')?.0;
                rest = remaining;
            }
            None
        }
        _ => None,
    }
}

fn target<'a, 'm>(
    module: &'m Module,
    call: &Call,
    (scope, source): (&str, Option<&Function<'_>>),
    (functions, uses, workspace): (&'a Functions<'m>, &Uses<'_>, &Workspace),
) -> Result<&'a Function<'m>, Unproven> {
    if let Some(reason) = call.reason {
        return Err(Unproven::Syntax(reason));
    }
    let Some(source) = source else {
        return Err(Unproven::Syntax(
            "The enclosing function has no unique unconditional definition",
        ));
    };
    let missing = "The path does not name one unconditional function in this crate target";
    let local = if let [name] = &call.path[..] {
        functions
            .get(&key(module, format!("{scope}.{name}")))
            .or_else(|| {
                let alias = uses
                    .get(&(Vec::as_slice(&call.scope), name.as_str()))
                    .and_then(|path| rooted(&module.target, scope, (*path)?))?;
                functions.get(&key(module, alias))
            })
    } else {
        rooted(&module.target, scope, &call.path)
            .or_else(|| relative(module, scope, call, uses))
            .and_then(|path| functions.get(&key(module, path)))
    };
    match local {
        Some(function) if function.test_build_only() && !source.test_build_only() => {
            Err(Unproven::TestBuildOnly)
        }
        Some(function) => Ok(function),
        None if through_dependency(module, call, uses, workspace) => {
            Err(Unproven::Syntax(CROSS_CRATE))
        }
        None => Err(Unproven::Syntax(missing)),
    }
}

/// The reason of a call into another crate. A name does not prove the target there: a glob, a
/// macro, an attribute or a manifest path can bind the name to another item. A target in another
/// crate is published only when the compiler evidence proves it (AD-3425).
const CROSS_CRATE: &str =
    "cross_crate_target_not_proven: the target is in another crate and no compiler evidence proves it";

/// Whether the call starts with a dependency of the manifest, written or reached by a `use`.
fn through_dependency(
    module: &Module,
    call: &Call,
    uses: &Uses<'_>,
    workspace: &Workspace,
) -> bool {
    let Some(krate) = workspace.crates.get(module.crate_index) else {
        return false;
    };
    let Some(head) = call.path.first() else {
        return false;
    };
    let first = match uses.get(&(Vec::as_slice(&call.scope), head.as_str())) {
        Some(Some(path)) => path.first(),
        Some(None) => None,
        None if call.path.len() > 1 => Some(head),
        None => None,
    };
    first.is_some_and(|name| {
        matches!(
            classify(name, krate, &module.scan.shadows, false),
            Some(Found::Edge(Named::Package { .. } | Named::Registry(_)))
        )
    })
}

fn relative(module: &Module, scope: &str, call: &Call, uses: &Uses<'_>) -> Option<String> {
    let [head, rest @ ..] = Vec::as_slice(&call.path) else {
        return None;
    };
    if matches!(String::as_str(head), "crate" | "self" | "super")
        || module.scan.conditional_bindings.contains(head)
        || module
            .scan
            .module_counts
            .get(&(call.scope.clone(), head.clone()))
            != Some(&1)
    {
        return None;
    }
    let prefix = match uses.get(&(Vec::as_slice(&call.scope), String::as_str(head))) {
        Some(path) => rooted(&module.target, scope, (*path)?)?,
        None => format!("{scope}.{head}"),
    };
    Some(qualified(&prefix, rest))
}

fn direct_uses(module: &Module) -> Uses<'_> {
    let scan = &module.scan;
    let mut uses = Uses::new();
    for reference in &scan.references {
        let Via::Use {
            binding: Some(binding),
            block: false,
            ..
        } = &reference.via
        else {
            continue;
        };
        if reference.absolute
            || reference.in_macro.is_some()
            || scan.conditional_bindings.contains(binding)
        {
            continue;
        }
        uses.entry((Vec::as_slice(&reference.scope), String::as_str(binding)))
            .and_modify(|path| *path = None)
            .or_insert(Some(Vec::as_slice(&reference.names)));
    }
    uses
}

#[cfg(test)]
#[path = "../tests/unit/written_paths_tests.rs"]
mod tests;
