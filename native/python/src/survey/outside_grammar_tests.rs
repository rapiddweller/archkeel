// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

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
    let res = format!("{RES}print(importlib.resources.files('app.sub').joinpath('a').is_file())\n");
    assert!(!closed_beside(&res, &["app"], &["csv"]));
    assert!(closed_beside(&res, &["apple"], &["csv"]));
    // A file without an import of `importlib` is not affected: it runs no module.
    assert!(closed_beside("import sys\nprint(1)\n", &["csv"], &["csv"]));
}
