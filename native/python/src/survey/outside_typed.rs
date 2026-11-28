// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The typed reads of the closed grammar of an outside script, and the shadow rule that they need
//! (#2087, AD-1211, AD-1540). A script that imports `importlib.metadata`, `.resources` or `.util`
//! holds nothing only when nothing beside it can shadow a module that these imports run, and when
//! each use is one of three reads whose value is a text, bytes or a bool.

use std::collections::HashSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Alias, CmpOp, Expr, ExprCall, ExprCompare, Identifier};

use super::{chain, text_of, texts, Grammar, IMPORTS};
use crate::module::Module;

/// The submodules of `importlib` that the typed reads need (AD-1540). An import of one is in the
/// grammar only when nothing beside the script can shadow a module that the import runs
/// (`shadow_free`).
pub(super) const TYPED_IMPORTS: [&str; 3] = [
    "importlib.metadata",
    "importlib.resources",
    "importlib.util",
];

/// The methods of a resource that only read it. `open` is not one: a path can be opened to write.
const READS: [&str; 4] = ["read_text", "read_bytes", "is_file", "is_dir"];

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
pub(super) fn shadow_free(
    module: &Module,
    beside: &HashSet<String>,
    stdlib: &HashSet<&str>,
) -> bool {
    let texts = named(module);
    beside
        .iter()
        .all(|name| !stdlib.contains(name.as_str()) && !texts.contains(name))
}

impl Grammar {
    /// `import sys`, or a plain `import importlib.metadata`, `.resources` or `.util`.
    pub(super) fn import(&mut self, alias: &Alias) -> bool {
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

    /// `importlib.metadata.version("text")`: the metadata of a distribution is a text, and no module
    /// is imported (AD-1540).
    pub(super) fn metadata_version(&self, call: &ExprCall) -> bool {
        chain(&call.func).as_deref() == Some("importlib.metadata.version")
            && self.typed.contains("importlib.metadata")
            && texts(call)
            && call.arguments.args.len() == 1
    }

    /// `importlib.util.find_spec("name") is None` (or `is not None`) with an undotted name: the
    /// lookup imports no package above the name, and only the test reads its value.
    pub(super) fn spec_test(&self, node: &ExprCompare) -> bool {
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
    pub(super) fn resource_read(&self, expr: &Expr) -> bool {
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

    pub(super) fn resource(&self, expr: &Expr) -> bool {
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
}

#[cfg(test)]
mod tests {
    use super::super::closed;
    use std::collections::HashSet;

    use crate::module::Module;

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
