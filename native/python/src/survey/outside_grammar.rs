// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The closed grammar of a read-only outside script and the loader calls of an outside file
//! (#1963, AD-1211).
//!
//! A script outside the scan roots holds nothing only when each statement and each expression
//! is in a small allow-list (`closed`). Anything else keeps the hold of AD-770. A call of a
//! loader or a resource API (`api_calls`) is a site for each module that a text of the file
//! names; with an argument that is not a text written in the source it is a site for every
//! module of the scan, because the name can be any of them.

use std::collections::HashSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Alias, CmpOp, ElifElseClause, Expr, ExprCall, ExprCompare, Identifier, Keyword, Stmt, UnaryOp,
};
use ruff_text_size::Ranged;

use super::super::call_count::builtin;
use super::super::hazards_names::IMPORT_FUNCTIONS;
use super::sites::{foreign, text_of};
use crate::module::Module;

/// The dotted name of a name or a chain of attributes on a name.
fn chain(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.id.to_string()),
        Expr::Attribute(node) => Some(format!(
            "{}.{}",
            chain(&node.value)?,
            Identifier::as_str(&node.attr)
        )),
        _ => None,
    }
}

/// True when each argument is a text written in the source and none is a keyword.
fn texts(call: &ExprCall) -> bool {
    let keywords: &[Keyword] = &call.arguments.keywords;
    keywords.is_empty() && call.arguments.args.iter().all(|arg| text_of(arg).is_some())
}

/// The calls that load a module, read a resource or run code by a name, besides the import
/// functions of `hazards_names` (`IMPORT_FUNCTIONS`). A name that is not a text written in the
/// source can be any module of the scan (#1963, AD-1211).
const NAME_APIS: [&str; 3] = ["find_spec", "distribution", "exec"];

/// The import functions that take an object and no name: they are no site here.
fn takes_a_name(api: &str) -> bool {
    !matches!(api, "load_module" | "exec_module" | "module_from_spec")
}

/// The calls that are an API only through `importlib`: the names are common.
const IMPORTLIB_APIS: [&str; 2] = ["files", "version"];

/// True when the name that the call hands to the API is not a text written in the source. The
/// name is the first argument; `import_module`, `__import__` and `find_spec` read the others too
/// (`package=`). A location (`spec_from_file_location("x", path)`) or the globals of an `exec`
/// name no module.
fn names_computed(call: &ExprCall, api: &str) -> bool {
    if matches!(api, "import_module" | "__import__" | "find_spec") {
        return !texts(call);
    }
    let keywords: &[Keyword] = &call.arguments.keywords;
    match call.arguments.args.first() {
        Some(first) => text_of(first).is_none(),
        None => keywords.iter().any(|k| text_of(&k.value).is_none()),
    }
}

/// One call of an outside file to a loader or a resource API.
pub(super) struct ApiCall {
    pub name: String,
    pub line: i64,
    /// An argument is not a text written in the source: the name can be any module.
    pub computed: bool,
}

/// The loader and resource calls of a file, by the name of the callee. A file that imports from
/// `importlib` also has `files` and `version` as such calls (an alias hides the chain).
pub(super) fn api_calls(module: &Module, names: &HashSet<String>) -> Vec<ApiCall> {
    struct Calls<'m> {
        module: &'m Module,
        names: &'m HashSet<String>,
        importlib: bool,
        found: Vec<ApiCall>,
    }
    impl<'a> Visitor<'a> for Calls<'_> {
        fn visit_stmt(&mut self, stmt: &'a Stmt) {
            match stmt {
                Stmt::Import(node) => {
                    let mut named = node.names.iter();
                    self.importlib |=
                        named.any(|a| Identifier::as_str(&a.name).starts_with("importlib"));
                }
                Stmt::ImportFrom(node) => {
                    let from = node.module.as_ref().map_or("", Identifier::as_str);
                    self.importlib |= from.starts_with("importlib");
                }
                _ => {}
            }
            visitor::walk_stmt(self, stmt);
        }
        fn visit_expr(&mut self, expr: &'a Expr) {
            if let Expr::Call(call) = expr {
                self.record(call);
            }
            visitor::walk_expr(self, expr);
        }
    }
    impl Calls<'_> {
        fn record(&mut self, call: &ExprCall) {
            let Some(name) = self.api(call) else {
                return;
            };
            let line = self.module.location(&call.range()).line;
            let computed = names_computed(call, &name) && !self.foreign_name(call, &name);
            // A name written in the source is judged by the site rules of AD-770 and AD-1049 for the
            // calls that were sites before; only the calls that are new sites are added here.
            let runpy = chain(&call.func).is_some_and(|t| t.starts_with("runpy."));
            // The calls that were no site before: a text as name names the modules that a text of
            // the file names. The other calls keep the site rules of AD-770 and AD-1049.
            let new_site = IMPORTLIB_APIS.contains(&String::as_str(&name))
                || matches!(
                    String::as_str(&name),
                    "distribution" | "run_module" | "run_path"
                )
                || runpy;
            if !computed && !new_site {
                return;
            }
            self.found.push(ApiCall {
                name,
                line,
                computed,
            });
        }

        /// A name that every value of which is provably no module of the scan (`f"tools.{x}"`,
        /// `"a" if c else "b"`) is no site: AD-770.
        fn foreign_name(&self, call: &ExprCall, api: &str) -> bool {
            let [only] = &*call.arguments.args else {
                return false;
            };
            let single = call.arguments.keywords.is_empty();
            single && matches!(api, "import_module" | "__import__") && foreign(only, self.names)
        }

        fn api(&self, call: &ExprCall) -> Option<String> {
            let text = chain(&call.func);
            let last = match &*call.func {
                Expr::Name(name) => name.id.to_string(),
                Expr::Attribute(node) => Identifier::as_str(&node.attr).to_owned(),
                _ => return None,
            };
            let runpy = text.as_deref().is_some_and(|t| t.starts_with("runpy."));
            let common = IMPORTLIB_APIS.contains(&String::as_str(&last)) && self.importlib;
            let named = NAME_APIS.contains(&String::as_str(&last))
                || (IMPORT_FUNCTIONS.contains(&String::as_str(&last)) && takes_a_name(&last));
            (named || runpy || common).then_some(last)
        }
    }
    let mut calls = Calls {
        module,
        names,
        importlib: false,
        found: Vec::new(),
    };
    calls.visit_body(&module.tree.body);
    calls.found
}

/// The only module that `import` may bind with no condition, without an alias: `sys` is built in,
/// so no file beside the script can shadow it. Any other import (`importlib.metadata` imports
/// `csv`, a sibling `csv.py` runs instead) can run code of the repository (Codex #2144).
const IMPORTS: [&str; 1] = ["sys"];

/// The submodules of `importlib` that the typed reads need (AD-1540). An import of one is in the
/// grammar only when nothing beside the script can shadow a module that the import runs
/// (`shadow_free`).
const TYPED_IMPORTS: [&str; 3] = [
    "importlib.metadata",
    "importlib.resources",
    "importlib.util",
];

/// The methods of a resource that only read it. `open` is not one: a path can be opened to write.
const READS: [&str; 4] = ["read_text", "read_bytes", "is_file", "is_dir"];

/// A name that no assignment may bind: `sys`, a builtin (it can change what `print` or a test
/// means) and any dunder name. A module binding `__path__`, `__loader__`, `__spec__`, `__all__` or
/// `__builtins__` changes how Python imports a name below the module (`import tool.sub` loads
/// `h/sub.py` after `__path__ = "h"`), and that runs code of the repository (verifier of #2144).
fn reserved(name: &str) -> bool {
    name == "sys"
        || name == "importlib"
        || builtin(name)
        || (name.starts_with("__") && name.ends_with("__"))
}

#[derive(Default)]
struct Grammar {
    /// The names that an assignment bound to a plain value: each is bound once.
    bound: HashSet<String>,
    /// The submodules of `importlib` that the file imports with no alias (`TYPED_IMPORTS`).
    typed: HashSet<&'static str>,
}

/// True when the whole file is in the closed grammar of a script that reads nothing but its own
/// texts and `sys.modules` (#1963, AD-1211): `import sys` without an alias, a name assigned once
/// from a plain value, `print` of plain values to the standard output with no keyword, `assert`
/// and `if` over a plain test, and nothing else. A plain value is a text, a number, a bool or
/// `None` written in the source, a name bound to one, `not` and `and`/`or` of plain values, and
/// `text in sys.modules`. The file imports nothing else (a file beside the script can shadow
/// `csv`, `contextlib` or any package that `importlib` imports), calls nothing else, writes no
/// path and defines nothing: it can write no binding of the scan and change no file of it.
pub(super) fn closed(module: &Module, beside: &HashSet<String>, stdlib: &HashSet<&str>) -> bool {
    let mut grammar = Grammar::default();
    if !module.tree.body.iter().all(|stmt| grammar.stmt(stmt)) {
        return false;
    }
    grammar.typed.is_empty() || shadow_free(module, beside, stdlib)
}

/// The first part of each text written in the file: a package that a typed read names.
fn named(module: &Module) -> HashSet<String> {
    struct Texts(HashSet<String>);
    impl<'a> Visitor<'a> for Texts {
        fn visit_expr(&mut self, expr: &'a Expr) {
            if let Some(text) = text_of(expr) {
                self.0
                    .insert(text.split('.').next().unwrap_or_default().to_owned());
            }
            visitor::walk_expr(self, expr);
        }
    }
    let mut walk = Texts(HashSet::new());
    walk.visit_body(&module.tree.body);
    walk.0
}

/// True when nothing beside the script can shadow a module that its imports and typed reads run.
/// The script directory comes first on `sys.path`: a `csv.py` there runs when `importlib.metadata`
/// imports `csv`, and a package there with the name of a text of the file runs when `files` or
/// `find_spec` names it (AD-1211, class rule). `beside` holds the names of the entries of the
/// directory of the file and of the repository root, the file itself included.
fn shadow_free(module: &Module, beside: &HashSet<String>, stdlib: &HashSet<&str>) -> bool {
    let texts = named(module);
    beside
        .iter()
        .all(|name| !stdlib.contains(name.as_str()) && !texts.contains(name))
}

impl Grammar {
    fn stmt(&mut self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::Pass(_) => true,
            Stmt::Import(node) => node.names.iter().all(|a| self.import(a)),
            Stmt::Expr(node) => self.statement_expr(&node.value),
            Stmt::Assign(node) => self.assign(&node.targets, &node.value),
            Stmt::Assert(node) => {
                let msg = node.msg.as_deref().is_none_or(|m| text_of(m).is_some());
                self.plain(&node.test) && msg
            }
            Stmt::If(node) => {
                self.plain(&node.test)
                    && node.body.iter().all(|s| self.stmt(s))
                    && node.elif_else_clauses.iter().all(|c| self.clause(c))
            }
            _ => false,
        }
    }

    /// `import sys`, or a plain `import importlib.metadata`, `.resources` or `.util`.
    fn import(&mut self, alias: &Alias) -> bool {
        let name = Identifier::as_str(&alias.name);
        if alias.asname.is_some() {
            return false;
        }
        if let Some(typed) = TYPED_IMPORTS.iter().find(|typed| **typed == name) {
            self.typed.insert(typed);
            return true;
        }
        IMPORTS.contains(&name)
    }

    fn clause(&mut self, clause: &ElifElseClause) -> bool {
        let test = clause.test.as_ref().is_none_or(|t| self.plain(t));
        test && clause.body.iter().all(|s| self.stmt(s))
    }

    /// `print(plain, ...)`, or a bare plain value.
    fn statement_expr(&self, expr: &Expr) -> bool {
        let Expr::Call(call) = expr else {
            return self.plain(expr);
        };
        let keywords: &[Keyword] = &call.arguments.keywords;
        let printed = matches!(&*call.func, Expr::Name(n) if n.id.as_str() == "print");
        printed && keywords.is_empty() && call.arguments.args.iter().all(|a| self.plain(a))
    }

    fn assign(&mut self, targets: &[Expr], value: &Expr) -> bool {
        let [Expr::Name(target)] = targets else {
            return false;
        };
        let name = target.id.to_string();
        let free = !reserved(&name) && !self.bound.contains(&name);
        let ok = free && self.plain(value);
        if ok {
            self.bound.insert(name);
        }
        ok
    }

    fn plain(&self, expr: &Expr) -> bool {
        match expr {
            Expr::NumberLiteral(_) | Expr::BooleanLiteral(_) | Expr::NoneLiteral(_) => true,
            Expr::StringLiteral(_) | Expr::FString(_) => text_of(expr).is_some(),
            Expr::Name(name) => self.bound.contains(name.id.as_str()),
            Expr::UnaryOp(node) => matches!(node.op, UnaryOp::Not) && self.plain(&node.operand),
            Expr::BoolOp(node) => node.values.iter().all(|v| self.plain(v)),
            Expr::Compare(node) => Self::sys_modules_test(node) || self.spec_test(node),
            Expr::Call(call) => self.metadata_version(call) || self.resource_read(expr),
            _ => false,
        }
    }

    /// `importlib.metadata.version("text")`: the metadata of a distribution is a text, and no module
    /// is imported (AD-1540).
    fn metadata_version(&self, call: &ExprCall) -> bool {
        chain(&call.func).as_deref() == Some("importlib.metadata.version")
            && self.typed.contains("importlib.metadata")
            && texts(call)
            && call.arguments.args.len() == 1
    }

    /// `importlib.util.find_spec("name") is None` (or `is not None`) with an undotted name: the
    /// lookup imports no package above the name, and only the test reads its value.
    fn spec_test(&self, node: &ExprCompare) -> bool {
        let ([Expr::Call(call), Expr::NoneLiteral(_)], [CmpOp::Is | CmpOp::IsNot]) =
            (&*node.operands, &*node.ops)
        else {
            return false;
        };
        let name = match &*call.arguments.args {
            [only] if call.arguments.keywords.is_empty() => text_of(only),
            _ => None,
        };
        chain(&call.func).as_deref() == Some("importlib.util.find_spec")
            && self.typed.contains("importlib.util")
            && name.is_some_and(|name| archkeel_facts::identity::is_identifier(&name))
    }

    /// `importlib.resources.files("a.b").joinpath("c")....read_text()` (or another method of
    /// `READS`): the value is a text, bytes or a bool, and no path of the resource is kept or
    /// written. The package `a.b` is imported; its code is a module of the scan or its own file.
    fn resource_read(&self, expr: &Expr) -> bool {
        let Expr::Call(call) = expr else {
            return false;
        };
        let Expr::Attribute(method) = &*call.func else {
            return false;
        };
        let keywords_ok = call.arguments.keywords.iter().all(|k| {
            k.arg
                .as_ref()
                .is_some_and(|a| matches!(a.as_str(), "encoding" | "errors"))
        }) && call
            .arguments
            .keywords
            .iter()
            .all(|k| text_of(&k.value).is_some());
        let args_ok = call.arguments.args.iter().all(|a| text_of(a).is_some());
        READS.contains(&Identifier::as_str(&method.attr))
            && keywords_ok
            && args_ok
            && self.resource(&method.value)
    }

    fn resource(&self, expr: &Expr) -> bool {
        let Expr::Call(call) = expr else {
            return false;
        };
        if let Expr::Attribute(next) = &*call.func {
            if Identifier::as_str(&next.attr) == "joinpath" {
                return texts(call) && self.resource(&next.value);
            }
        }
        chain(&call.func).as_deref() == Some("importlib.resources.files")
            && self.typed.contains("importlib.resources")
            && texts(call)
            && call.arguments.args.len() == 1
            && text_of(&call.arguments.args[0])
                .is_some_and(|name| name.split('.').all(archkeel_facts::identity::is_identifier))
    }

    /// `text in sys.modules`, `text not in sys.modules`.
    fn sys_modules_test(node: &ExprCompare) -> bool {
        let ([left, right], [op]) = (&*node.operands, &*node.ops) else {
            return false;
        };
        matches!(op, CmpOp::In | CmpOp::NotIn)
            && text_of(left).is_some()
            && chain(right).as_deref() == Some("sys.modules")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed_text(source: &str) -> bool {
        closed_beside(source, &[], &[])
    }

    /// `beside` are the names of the entries beside the file, `stdlib` the standard modules.
    fn closed_beside(source: &str, beside: &[&str], stdlib: &[&str]) -> bool {
        let tree = crate::test_tree(source, 12).expect("the probe parses");
        let module = Module::new(
            "scripts/t.py".into(),
            "scripts.t".into(),
            source.into(),
            tree,
        );
        let beside: HashSet<String> = beside.iter().map(|name| (*name).to_owned()).collect();
        closed(&module, &beside, &stdlib.iter().copied().collect())
    }

    #[test]
    fn a_plain_script_is_closed() {
        assert!(closed_text(
            "import sys\nname = 'x'\nprint(name, 'a' in sys.modules)\n"
        ));
    }

    #[test]
    fn no_dunder_name_and_no_builtin_name_is_bound_inside_the_grammar() {
        for name in [
            "__path__",
            "__loader__",
            "__all__",
            "__spec__",
            "__builtins__",
            "__file__",
            "__x__",
            "len",
            "str",
            "open",
            "__import__",
            "sys",
            "print",
        ] {
            assert!(
                !closed_text(&format!("import sys\n{name} = 'x'\n")),
                "{name}"
            );
        }
        assert!(closed_text("import sys\n_x_ = 'x'\n__y = 'x'\nx__ = 'x'\n"));
    }

    const META: &str = "import importlib.metadata\n";
    const SPEC: &str = "import importlib.util\n";
    const RES: &str = "import importlib.resources\n";

    #[test]
    fn typed_reads_with_a_proven_receiver_are_closed() {
        for source in [
            "import importlib.metadata\nv = importlib.metadata.version('pip')\nprint(v)\n",
            "import importlib.util\nassert importlib.util.find_spec('zzz') is None\n",
            "import importlib.util\nassert importlib.util.find_spec('zzz') is not None, 'no'\n",
            "import importlib.resources\nt = importlib.resources.files('app.pkg')\\\n.joinpath('a', 'b').read_text()\nprint(t)\n",
            "import importlib.resources\nprint(importlib.resources.files('app').joinpath('a').is_file())\n",
            "import importlib.resources\nt = importlib.resources.files('app').joinpath('a').read_text(encoding='utf-8')\n",
            "import sys\nimport importlib.metadata\nprint('a' in sys.modules, importlib.metadata.version('x'))\n",
        ] {
            assert!(closed_text(source), "{source}");
        }
    }

    #[test]
    fn every_other_use_of_importlib_keeps_the_hold() {
        for source in [
            // The receiver is not proven, or the call is not the typed read.
            "import importlib.util\nassert importlib.util.find_spec('a.b') is None\n",
            "import importlib.util\nname = 'a'\nassert importlib.util.find_spec(name) is None\n",
            "import importlib.util\nassert importlib.util.find_spec('a', 'b') is None\n",
            "import importlib.util\nassert importlib.util.find_spec(name='a') is None\n",
            "import importlib.util\nspec = importlib.util.find_spec('a')\n",
            "import importlib.util\nprint(importlib.util.find_spec('a'))\n",
            "import importlib.util\nassert importlib.util.find_spec('a').loader is None\n",
            "import importlib.util\nassert importlib.util.find_spec('') is None\n",
            "import importlib.metadata\nname = 'a'\nprint(importlib.metadata.version(name))\n",
            "import importlib.metadata\nprint(importlib.metadata.distribution('a'))\n",
            "import importlib.metadata\nprint(importlib.metadata.entry_points())\n",
            "import importlib.resources\nroot = importlib.resources.files('app')\n",
            "import importlib.resources\nimportlib.resources.files('app').joinpath('a').write_text('x')\n",
            "import importlib.resources\nn = importlib.resources.files('app').joinpath('a').write_text('x')\n",
            "import importlib.resources\nprint(importlib.resources.files('app').joinpath('a').write_bytes('x'))\n",
            "import importlib.resources\nn = importlib.resources.files('app').joinpath('a').unlink()\n",
            "import importlib.resources\nn = importlib.resources.files('app').joinpath('a').open('w')\n",
            "import importlib.resources\nn = importlib.resources.files('app').joinpath('a').touch()\n",
            "import importlib.resources\nimportlib.resources.files('app').joinpath('a').open('w')\n",
            "import importlib.resources\nimportlib.resources.files('app').joinpath('a').unlink()\n",
            "import importlib.resources\nimportlib.resources.files('app').read_text(1)\n",
            "import importlib.resources\nimportlib.resources.files(f'a{x}').joinpath('a').read_text()\n",
            "import importlib.resources\nimportlib.resources.files('app').joinpath(x).read_text()\n",
            "import importlib.resources\nimportlib.resources.files('app').joinpath('a').read_text(encoding=x)\n",
            "import importlib.resources\nimportlib.resources.files('a b').joinpath('a').read_text()\n",
            "import importlib.resources\nprint(importlib.resources.read_text('app', 'a'))\n",
            // An import with an alias, a from-import, a bare `importlib`, or another submodule.
            "import importlib.util as u\nassert u.find_spec('a') is None\n",
            "from importlib.metadata import version\nprint(version('a'))\n",
            "import importlib\nprint(importlib.metadata.version('a'))\n",
            "import importlib.machinery\nprint(1)\n",
            // A read without its import, a rebound name, a read compared with an object.
            "print(importlib.metadata.version('a'))\n",
            "import importlib.metadata\nimportlib = 1\nprint(importlib.metadata.version('a'))\n",
            "import importlib.metadata\nimportlib.metadata.version = 1\n",
            "import importlib.metadata\nprint(importlib.metadata.version('a') == other)\n",
            "import importlib.util\nassert importlib.util.find_spec('a') == other\n",
        ] {
            assert!(!closed_text(source), "{source}");
        }
    }

    #[test]
    fn a_module_beside_the_script_that_could_shadow_a_run_import_keeps_the_hold() {
        let source = format!("{META}print(importlib.metadata.version('x'))\n");
        assert!(closed_beside(&source, &["tool", "other"], &["csv"]));
        // A `csv.py`, `csv/` or `csv.pyc` beside the script runs when `importlib.metadata` imports `csv`.
        assert!(!closed_beside(&source, &["tool", "csv"], &["csv", "os"]));
        // The file itself counts: a script named `csv.py` is imported as `csv`.
        assert!(!closed_beside(&source, &["csv"], &["csv"]));
        let spec = format!("{SPEC}assert importlib.util.find_spec('zzz') is None\n");
        assert!(closed_beside(&spec, &["tool"], &["csv"]));
        // A package with the name of a text of the file runs when the read names it.
        assert!(!closed_beside(&spec, &["zzz"], &["csv"]));
        let res =
            format!("{RES}print(importlib.resources.files('app.sub').joinpath('a').is_file())\n");
        assert!(!closed_beside(&res, &["app"], &["csv"]));
        assert!(closed_beside(&res, &["apple"], &["csv"]));
        // A file without an import of `importlib` is not affected: it runs no module.
        assert!(closed_beside("import sys\nprint(1)\n", &["csv"], &["csv"]));
    }
}
