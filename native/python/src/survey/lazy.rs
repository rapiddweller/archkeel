// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The lazy import module (AD-560): a module-level `__getattr__` that imports the module of a
//! table by `import_module`, as `pydantic/__init__.py` does.
//!
//! The table (`lazy_table.rs`) and the function (`lazy_flow.rs`) bound each argument of each call
//! to a finite set of strings. The targets of a call are all candidates of the product of its
//! arguments, each resolved with `importlib.util.resolve_name`. A candidate that is a module of
//! the project, or a module outside the project, is an import record; a candidate that no regular
//! package of the project holds is no import. The sites that the proof covers are not gaps: the
//! calls, their import statement, the `globals()` writes of the keys and the `__spec__.parent`
//! reads of the table. Any other site of the module stays a gap.
//!
//! AD-654: the value that the function returns for each key (`lazy_return.rs`), when each binder
//! of the key in the module agrees with it (`lazy_agree.rs`) and the key names no submodule that
//! the value is not.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtFunctionDef};
use ruff_text_size::{Ranged, TextRange};

use super::binders::{first_part, Binders};
use super::hazards;
use super::lazy_agree::{agrees, import_values};
use super::lazy_branch;
pub(super) use super::lazy_cover::Lazy;
use super::lazy_cover::Source;
use super::lazy_flow::{self as flow, Call, Callee};
use super::lazy_return;
use super::lazy_table as table;
use super::literal;
use crate::module::Module;

#[cfg(test)]
#[path = "lazy_table_tests.rs"]
mod tests;

/// The proof of each module, in the order of `modules`.
/// The fixed literal calls of each module: a lazy-table load computes its name, so it is no string import.
pub(super) fn fixed(
    literals: &[(usize, TextRange, String)],
    lazy: &[Lazy],
    modules: usize,
) -> Vec<HashMap<TextRange, String>> {
    let table: HashSet<(usize, TextRange)> = lazy
        .iter()
        .enumerate()
        .flat_map(|(index, item)| item.computed.iter().map(move |range| (index, *range)))
        .collect();
    let mut found = vec![HashMap::new(); modules];
    for (index, range, target) in literals {
        if !table.contains(&(*index, *range)) {
            found[*index].insert(*range, target.clone());
        }
    }
    for (index, item) in lazy.iter().enumerate() {
        found[index].extend(item.fixed.iter().cloned());
    }
    found
}

pub(super) fn find(modules: &[Module], binders: &[Binders], namespace: &str) -> Vec<Lazy> {
    let known: HashMap<&str, usize> = modules
        .iter()
        .enumerate()
        .map(|(index, module)| (module.name.as_str(), index))
        .collect();
    let world = World {
        modules,
        binders,
        known,
        project: first_part(namespace),
    };
    (0..modules.len())
        .map(|index| world.of(index).unwrap_or_default())
        .collect()
}

struct World<'a> {
    modules: &'a [Module],
    binders: &'a [Binders],
    known: HashMap<&'a str, usize>,
    project: &'a str,
}

impl World<'_> {
    fn of(&self, index: usize) -> Option<Lazy> {
        let module = &self.modules[index];
        let count = |name: &str| self.count(index, name);
        let function = getattr(module, &count)?;
        let used = names(function);
        let Some(table) = table::find(module, &count, &used) else {
            return self.branch(index, function);
        };
        let elsewhere = self.modules.iter().enumerate();
        if elsewhere
            .into_iter()
            .any(|(other, item)| other != index && item.text().contains(&table.name))
        {
            return None;
        }
        let callee = callee(module, &count);
        let flow = flow::analyze(function, &table, callee.0);
        let free = |name: &str| count(name) == Some(0);
        let resolve = |name: &str, package: Option<&str>| self.module_name(name, package);
        let cx = lazy_return::Context {
            callee: callee.0,
            free: &free,
            resolve: &resolve,
        };
        let sources = lazy_return::sources(function, &table, &cx);
        let mut found = Lazy {
            exempt: table.exempt.clone(),
            targets: Vec::new(),
            computed: Vec::new(),
            fixed: Vec::new(),
            sources: self.agreed(index, sources),
        };
        found.exempt.extend(flow.exempt);
        let mut by_name = false;
        for call in &flow.calls {
            if let (true, [name]) = (call.literal, call.names.as_slice()) {
                found.fixed.push((call.range, name.clone()));
            }
            let Some((candidates, loader)) = self.candidates(call) else {
                continue;
            };
            // A loader candidate (`pdb.main`) can reach more than the table names, so the call stays
            // a site. The proven edges of the other candidates stay edges (#2025).
            if !loader {
                by_name |= call.by_name;
                found.exempt.push(call.callee);
            }
            if !call.literal {
                found.computed.push(call.range);
            }
            let others = candidates.into_iter().filter(|name| name != &module.name);
            for target in others.filter(|name| self.imports(name)) {
                found.targets.push((call.range, target));
            }
        }
        if by_name {
            found.exempt.extend(callee.1);
        }
        Some(found)
    }

    /// The lazy `__getattr__` that names each export in a branch (#2232, `lazy_branch.rs`): a key
    /// is proven when its `from` statement names a class, a function or an instance of a plain
    /// class of a module of the scan. A name that can be a module, or a binding that another
    /// statement of the target changes, proves nothing and the use stays held.
    fn branch(&self, index: usize, function: &StmtFunctionDef) -> Option<Lazy> {
        let module = &self.modules[index];
        let free = |name: &str| self.count(index, name) == Some(0);
        let package = table::parent(module);
        let sources = lazy_branch::branches(function, &free)?
            .into_iter()
            .filter_map(|branch| {
                let target = match branch.level {
                    0 => branch.module.clone(),
                    level => resolve(
                        &format!("{}{}", ".".repeat(level as usize), branch.module),
                        &package,
                    )?,
                };
                let proven = self.object_of(&target, &branch.name, 0);
                proven.then_some((branch.key, Source::Attr(target, branch.name)))
            })
            .collect();
        Some(Lazy {
            exempt: Vec::new(),
            targets: Vec::new(),
            sources: self.agreed(index, sources),
        })
    }

    /// True when `name` is bound once in the module `target` of the scan, by a re-export of such a
    /// name, or by a plain class or
    /// function (no decorator, so nothing can replace the object), or by a call of a plain class of
    /// that module: a class object, a function or an instance of a class that no base, keyword or
    /// decorator changes is never a module.
    fn object_of(&self, target: &str, name: &str, depth: usize) -> bool {
        let Some(at) = self.known.get(target).copied() else {
            return false;
        };
        if self.binders[at].count(name) != Some(1) || depth > REEXPORTS {
            return false;
        }
        let body = &self.modules[at].tree.body;
        // A name that one `from` statement binds is the name of another module: follow it.
        let package = table::parent(&self.modules[at]);
        let imported = import_values(body, &package);
        if let [(_, Source::Attr(module, next))] = imported
            .iter()
            .filter(|(bound, _)| bound == name)
            .collect::<Vec<_>>()
            .as_slice()
        {
            return self.object_of(module, next, depth + 1);
        }
        // A plain class has no decorator, base, keyword or type parameter: no metaclass, own or
        // inherited, can make its creation or its call return a module.
        let plain = |node: &ruff_python_ast::StmtClassDef| {
            node.decorator_list.is_empty() && node.arguments.is_none() && node.type_params.is_none()
        };
        let plain_class = |class: &str| {
            self.binders[at].count(class) == Some(1)
                && body
                    .iter()
                    .any(|stmt| matches!(stmt, Stmt::ClassDef(node) if node.name.as_str() == class && plain(node)))
        };
        body.iter().any(|stmt| match stmt {
            Stmt::ClassDef(node) => node.name.as_str() == name && plain(node),
            Stmt::FunctionDef(node) => {
                node.name.as_str() == name && node.decorator_list.is_empty()
            }
            Stmt::Assign(node) => {
                let [Expr::Name(target)] = node.targets.as_slice() else {
                    return false;
                };
                matches!(&*node.value, Expr::Call(call)
                    if target.id.as_str() == name
                        && matches!(&*call.func, Expr::Name(class) if plain_class(class.id.as_str())))
            }
            _ => false,
        })
    }

    /// The module that `import_module(name, package)` names, when it is a module name and no trojan horse.
    fn module_name(&self, name: &str, package: Option<&str>) -> Option<String> {
        let target = match (name.starts_with('.'), package) {
            (false, _) => name.to_owned(),
            (true, Some(package)) if !package.is_empty() => resolve(name, package)?,
            (true, _) => return None,
        };
        let named = target
            .split('.')
            .all(archkeel_facts::identity::is_identifier);
        (named && hazards::hazard(&target).is_none()).then_some(target)
    }

    /// The proven keys whose binders in the module agree with the value, and whose name is no
    /// submodule or package directory unless the value is that module.
    fn agreed(&self, index: usize, sources: BTreeMap<String, Source>) -> BTreeMap<String, Source> {
        let module = &self.modules[index];
        let binders = &self.binders[index];
        let package = table::parent(module);
        let imports = import_values(&module.tree.body, &package);
        let mut stars = Vec::new();
        for (level, name) in &binders.stars {
            let dots = ".".repeat(*level as usize);
            let target = match *level {
                0 => Some(name.clone()),
                _ => resolve(&format!("{dots}{name}"), &package),
            };
            let Some(other) = target
                .as_ref()
                .and_then(|name| self.known.get(name.as_str()))
            else {
                return BTreeMap::new();
            };
            if !self.binders[*other].all_literal {
                return BTreeMap::new();
            }
            stars.push((
                target.unwrap_or_default(),
                &self.binders[*other].all_exports,
            ));
        }
        sources
            .into_iter()
            .filter(|(key, source)| {
                let child = format!("{}.{key}", module.name);
                let below = format!("{child}.");
                let named = self.known.contains_key(child.as_str())
                    || self
                        .modules
                        .iter()
                        .any(|item| item.name.starts_with(&below));
                if named && *source != Source::Module(child) {
                    return false;
                }
                let plain = imports.iter().filter(|(name, _)| name == key);
                let agreeing = plain
                    .filter(|(_, value)| agrees(value, source, &module.name))
                    .count();
                let starred = stars.iter().filter(|(_, all)| all.contains(key));
                let star_ok = starred
                    .clone()
                    .all(|(target, _)| *source == Source::Attr(target.clone(), key.clone()));
                binders.count_beside_stars(key) == Some(agreeing) && star_ok
            })
            .collect()
    }

    /// How often a binder binds the name in the module. A star import binds a name only when the
    /// module that it names has a literal `__all__` that lists the name; any other star import
    /// makes the count unknown.
    fn count(&self, index: usize, name: &str) -> Option<usize> {
        let own = &self.binders[index];
        if let Some(count) = own.count(name) {
            return Some(count);
        }
        let count = own.count_beside_stars(name)?;
        for (level, module) in &own.stars {
            let dots = ".".repeat(*level as usize);
            let target = match *level {
                0 => module.clone(),
                _ => resolve(
                    &format!("{dots}{module}"),
                    &table::parent(&self.modules[index]),
                )?,
            };
            let other = &self.binders[*self.known.get(target.as_str())?];
            if !other.all_literal || other.all_exports.contains(name) {
                return None;
            }
        }
        Some(count)
    }

    /// The modules that a call can import, or `None` when a candidate is no module name. The flag is
    /// true when a candidate is a trojan horse (`hazards::hazard`): that candidate is no edge.
    fn candidates(&self, call: &Call) -> Option<(BTreeSet<String>, bool)> {
        let none = [String::new()];
        let packages: &[String] = call.packages.as_deref().unwrap_or(&none);
        let mut out = BTreeSet::new();
        for name in &call.names {
            for package in packages {
                let relative = name.starts_with('.');
                let given = call.packages.is_some() && !package.is_empty();
                let resolved = match (relative, given) {
                    (false, _) => name.clone(),
                    (true, true) => match resolve(name, package) {
                        Some(found) => found,
                        None => continue,
                    },
                    (true, false) => continue,
                };
                out.insert(resolved);
            }
        }
        if !out
            .iter()
            .all(|name| name.split('.').all(archkeel_facts::identity::is_identifier))
        {
            return None;
        }
        let before = out.len();
        out.retain(|name| hazards::hazard(name).is_none());
        let loader = out.len() != before;
        Some((out, loader))
    }

    /// True when the candidate is an import: outside the project, a module of it, or a name that
    /// the survey cannot show to be absent from a regular package.
    fn imports(&self, target: &str) -> bool {
        if first_part(target) != self.project || self.known.contains_key(target) {
            return true;
        }
        let mut prefix = String::new();
        for part in target.split('.') {
            let parent = prefix.clone();
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(part);
            if !self.known.contains_key(prefix.as_str()) {
                // The first missing part: its package must be a module that never names `__path__`.
                let package = self.known.get(parent.as_str());
                return package.is_none_or(|at| self.modules[*at].text().contains("__path__"));
            }
        }
        true
    }
}

/// The re-exports that a lazy export follows to its definition (`pkg.__init__` of a package).
const REEXPORTS: usize = 4;

/// `importlib.util.resolve_name` for a relative name and a package.
fn resolve(name: &str, package: &str) -> Option<String> {
    let level = name.chars().take_while(|char| *char == '.').count();
    let rest = &name[level..];
    if package.matches('.').count() + 1 < level {
        return None;
    }
    let base = package.rsplitn(level, '.').last()?;
    Some(if rest.is_empty() {
        base.to_owned()
    } else {
        format!("{base}.{rest}")
    })
}

/// The module-level `def __getattr__(name)`, bound once, plain.
fn getattr<'a>(
    module: &'a Module,
    count: &dyn Fn(&str) -> Option<usize>,
) -> Option<&'a StmtFunctionDef> {
    if count("__getattr__") != Some(1) {
        return None;
    }
    module.tree.body.iter().find_map(|stmt| match stmt {
        Stmt::FunctionDef(node)
            if node.name.as_str() == "__getattr__"
                && !node.is_async
                && node.decorator_list.is_empty()
                && node.type_params.is_none() =>
        {
            Some(node)
        }
        _ => None,
    })
}

/// The names that the body of the function reads.
fn names(function: &StmtFunctionDef) -> HashSet<String> {
    struct Names(HashSet<String>);
    impl<'a> Visitor<'a> for Names {
        fn visit_expr(&mut self, expr: &'a Expr) {
            if let Expr::Name(node) = expr {
                self.0.insert(node.id.to_string());
            }
            visitor::walk_expr(self, expr);
        }
    }
    let mut walk = Names(HashSet::new());
    walk.visit_body(&function.body);
    walk.0
}

/// The ranges of the `from importlib import import_module` statements.
struct Imports(Vec<TextRange>);

impl<'a> Visitor<'a> for Imports {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ImportFrom(node) = stmt {
            let named = matches!(node.names.as_slice(), [alias]
                if alias.name.as_str() == "import_module" && alias.asname.is_none());
            let module = node.module.as_ref().map(|name| name.as_str());
            if named && module == Some("importlib") && node.level == 0 {
                self.0.push(stmt.range());
            }
        }
        visitor::walk_stmt(self, stmt);
    }
}

/// The proof of the import function, and the ranges of the import statements that bind it.
fn callee(module: &Module, count: &dyn Fn(&str) -> Option<usize>) -> (Callee, Vec<TextRange>) {
    let mut walk = Imports(Vec::new());
    walk.visit_body(&module.tree.body);
    let plain = literal::plain_importlib(&module.tree);
    let callee = Callee {
        from_import: !walk.0.is_empty() && count("import_module") == Some(walk.0.len()),
        plain: plain > 0 && count("importlib") == Some(plain),
    };
    (callee, walk.0)
}
