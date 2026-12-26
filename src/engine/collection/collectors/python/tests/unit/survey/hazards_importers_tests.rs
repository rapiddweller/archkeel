// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The standard library names that import a module by a string or hand out a code object
//! (AD-1059, #1969, #1970). The names resolve through the import bindings of the module: the same
//! name on a project function or method is no site. CPython runs the plants of the same forms in
//! `tests/test_collector_false_pass_python_stdlib_importers.py`.

use super::*;
use crate::survey::hazards_split::split_for_tests;

fn details(source: &str) -> Vec<String> {
    clear_details(source)
}

#[test]
fn annotation_metadata_is_data_but_its_expressions_still_run() {
    let imports = "from typing import Annotated as A\nimport typing as t\n";
    for expr in [
        "A[int, \"__import__('app')\"]",
        "A[int, '__import__', '__globals__']",
        "A[int, 'free text']",
        "t.Annotated[list[int], \"eval('1')\"]",
        "\"A[int, '__import__(1)']\"",
    ] {
        assert!(
            details(&format!("{imports}x: {expr}\n")).is_empty(),
            "{expr}"
        );
    }
    for expr in [
        "A[\"__import__('app')\", 'doc']",
        "A[int, __import__(name)]",
        "A[int, eval('1')]",
        "other.Annotated[int, \"__import__('app')\"]",
        "A[int, getattr(obj, '__globals__')]",
    ] {
        assert!(
            !details(&format!("{imports}x: {expr}\n")).is_empty(),
            "{expr}"
        );
    }
}

#[test]
fn annotation_alias_values_keep_executable_forward_references() {
    for head in ["Alias: TA", "Alias: 'TA'", "type Alias"] {
        let source =
            format!("from typing import TypeAlias as TA\n{head} = list[\"__import__('app')\"]\n");
        assert_eq!(details(&source), ["__import__"], "{head}");
    }
}

#[test]
fn matching_a_namespace_attribute_exposes_the_binding() {
    for name in ["__globals__", "f_globals", "f_locals", "__dict__"] {
        let source = format!("match obj:\n    case object({name}=ns): ns['files']('app')\n");
        assert_eq!(details(&source), vec![name]);
    }
    assert!(details("match obj:\n    case object(value=ns): pass\n").is_empty());
}

#[test]
fn file_config_import_is_a_door_but_its_use_is_a_window() {
    for (import, callee) in [
        ("from logging.config import fileConfig\n", "fileConfig"),
        ("from logging.config import fileConfig as apply\n", "apply"),
    ] {
        assert!(details(import).is_empty(), "{import}");
        assert_eq!(
            details(&format!("{import}{callee}(config.config_file_name)\n")),
            vec!["logging.config.fileConfig"]
        );
    }
}

#[test]
fn a_reexported_file_config_call_is_a_window_at_the_call() {
    let sources = [
        (
            "app/config.py",
            "app.config",
            "from logging.config import fileConfig as load\n",
        ),
        (
            "app/facade.py",
            "app.facade",
            "from .config import load as configure\n",
        ),
        (
            "app/use.py",
            "app.use",
            "from app.facade import configure as run\nrun('x.ini')\n",
        ),
    ];
    let modules: Vec<_> = sources
        .iter()
        .map(|(path, name, source)| {
            let tree = crate::test_tree(source, 14).expect("valid probe");
            Module::new((*path).into(), (*name).into(), (*source).into(), tree)
        })
        .collect();
    let binders: Vec<_> = modules
        .iter()
        .map(|module| Binders::of(&module.tree))
        .collect();
    let (_, found) = split_for_tests(&modules, &binders);
    let locations: Vec<_> = found
        .iter()
        .map(|(index, site)| {
            (
                *index,
                modules[*index].location(&site.range).line,
                site.kind,
            )
        })
        .collect();
    assert_eq!(locations, vec![(2, 2, DYNAMIC)]);
}

#[test]
fn an_unresolved_logging_configuration_call_keeps_its_gap() {
    for source in [
        "def configure(module):\n    module.fileConfig('x.ini')\n",
        "from provider import fileConfig as configure\nconfigure('x.ini')\n",
    ] {
        assert_eq!(
            details(source),
            vec!["unresolved logging configuration call"],
            "{source}"
        );
    }
    assert!(details("def fileConfig(value):\n    return value\nfileConfig(1)\n").is_empty());
}

#[test]
fn a_standard_library_importer_by_a_string_is_a_site_in_each_binding_form() {
    for source in [
        "import logging.config\nlogging.config.dictConfig({})\n",
        "import logging.config as lc\nlc.dictConfig({})\n",
        "from logging.config import dictConfig as dc\ndc({})\n",
        "from logging import config\nconfig.fileConfig('x.ini')\n",
        "from logging.config import *\ndictConfig({})\n",
        "import unittest\nunittest.TestLoader().loadTestsFromName('a')\n",
        "import unittest as u\nu.defaultTestLoader.loadTestsFromNames(['a'])\n",
        "from unittest import TestLoader as L\nL().discover('t')\n",
        "from unittest.loader import defaultTestLoader\n",
        "import unittest\nunittest.main(module='a')\n",
        "import unittest\nunittest.main(module=None, argv=['x', 'a'])\n",
        "import unittest\nunittest.main(defaultTest='a')\n",
        "import unittest\nunittest.main('a')\n",
        "import unittest\nunittest.main(**options)\n",
        "import unittest\nunittest.main(*arguments)\n",
        "import unittest\nunittest.TestProgram(module='a')\n",
        "import unittest\nrun = unittest.main\n",
        // The import of the name is the site: a later call cannot show its arguments.
        "from unittest import main as m\nm(module='a')\n",
        "from unittest import *\n",
        "import xml.sax\nxml.sax.make_parser(['a'])\n",
        "import xml.sax\nxml.sax.make_parser(parser_list=['a'])\n",
        "from xml.sax import make_parser\n",
        "import xml.sax\nxml.sax._create_parser('a')\n",
        "import dis\ndis.Bytecode(f).codeobj\n",
        "import dis\nlist(dis.get_instructions(f))\n",
        "import dis as d\nd._get_code_object(f)\n",
        "from dis import Bytecode\n",
        "from dis import *\n",
        "import inspect\ninspect.dis.get_instructions(f)\n",
        "import cProfile\ncProfile.run('import a')\n",
        "import cProfile\ncProfile.Profile().run('import a')\n",
        "import profile\nprofile.runctx('import a', {}, {})\n",
        "import trace\ntrace.Trace().run('import a')\n",
        "import bdb\nclass B(bdb.Bdb): ...\n",
        "import pdb\npdb.run('import a')\n",
        "help('a')\n",
        "import warnings\nwarnings._setoption('ignore::a.X')\n",
        "import multiprocessing.spawn\nmultiprocessing.spawn.prepare({})\n",
        // A star import binds a hazard name that the module holds directly.
        "from sys import *\n",
        "from unittest.mock import *\n",
    ] {
        assert!(!details(source).is_empty(), "{source}");
    }
}

#[test]
fn importer_calls_keep_a_site_even_without_a_named_module() {
    for source in [
        "import unittest\nunittest.main()\n",
        "import unittest\nunittest.main(verbosity=2, exit=False)\n",
        "import unittest as u\nu.main(failfast=True)\n",
        "import xml.sax\nxml.sax.make_parser()\n",
    ] {
        assert!(!details(source).is_empty(), "{source}");
    }
    for source in [
        "import logging\nlogging.getLogger('x').info('y')\n",
        "import logging.handlers\nh = logging.handlers.RotatingFileHandler\n",
        "import dis\ndis.dis(f)\ndis.opname[1]\n",
        "import pickletools\npickletools.dis(b'N.')\n",
        "from xml.sax.saxutils import escape\n",
        "import unittest\nclass T(unittest.TestCase): ...\nunittest.TextTestRunner()\n",
        "import tracemalloc\ntracemalloc.start()\n",
        "def dictConfig(x):\n    return x\ndictConfig({})\n",
        "class C:\n    def dictConfig(self, x):\n        return x\nC().dictConfig({})\n",
        "class L:\n    def loadTestsFromName(self, n):\n        return n\nL().loadTestsFromName('a')\n",
        "def run(logging):\n    logging.config.dictConfig({})\n",
        "def go(profile):\n    return profile.run()\n",
        "class W:\n    codeobj = 1\nx = W().codeobj\n",
        "import argparse\nargparse.ArgumentParser().add_argument('-x', help='x')\n",
    ] {
        assert_eq!(details(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_star_import_of_a_module_that_holds_no_hazard_name_is_no_site() {
    for source in ["from os.path import *\n", "from collections import *\n"] {
        assert_eq!(details(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn annotation_strings_follow_each_assigned_target_only_when_a_value_exists() {
    for assignment in ["a = b = \"eval('x')\"", "b: str = \"eval('x')\""] {
        assert!(!details(&format!("{assignment}\nclass C:\n    x: b\n")).is_empty());
    }
    assert!(details("b: str\nclass C:\n    x: b\n").is_empty());
}

#[test]
fn a_string_annotation_is_read_as_code_and_a_hazard_in_it_is_a_site() {
    for source in [
        "class K:\n    x: \"__import__('a.b')\"\n",
        "def f(x: \"__import__('a.b')\"): ...\n",
        "def f() -> \"__import__('a.b')\": ...\n",
        "def f(*, x: \"__import__('a.b')\" = 1): ...\n",
        "x: \"List[__import__('a.b')]\" = []\n",
        "x: List[\"__import__('a.b')\"] = []\n",
        "import unittest\nx: \"unittest.main(module='a')\"\n",
        "from typing import ForwardRef\nForwardRef(\"__import__('a.b')\")\n",
        "import typing\ntyping.ForwardRef(\"eval('x')\")\n",
    ] {
        assert!(!details(source).is_empty(), "{source}");
    }
}

#[test]
fn a_string_annotation_without_a_hazard_and_a_literal_value_are_no_site() {
    for source in [
        "x: \"List[int]\" = []\n",
        "x: \"Annotated[int, Field(gt=0)]\"\n",
        "def f(x: \"Foo\") -> \"Bar\": ...\n",
        "from typing import Literal\nx: Literal[\"eval\", \"exec\"]\n",
        "from typing import Literal\nx: Literal[\"not code\"]\n",
        "import typing\nx: typing.Literal[\"help\"]\n",
        "from typing import ForwardRef\nForwardRef(\"Foo\")\n",
        "s = \"__import__('a.b')\"\n",
    ] {
        assert_eq!(details(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_nested_annotation_keeps_the_written_loader() {
    let nest = format!(
        "x: \"{}__import__('a.b'){}\"\n",
        "[".repeat(150),
        "]".repeat(150)
    );
    assert_eq!(details(&nest), ["__import__"]);
}

#[test]
fn unread_evaluated_text_keeps_an_annotation_site() {
    let expr = r"(__import__('app.service'), '\N{TANGUT IDEOGRAPH-17000}', int)[2]";
    let nested = format!("{}{expr}{}", "(".repeat(150), ")".repeat(150));
    for source in [
        format!("x: r\"{nested}\"\n"),
        format!("ref = r\"{nested}\"\nx: ref\n"),
        "x: \"not valid code (\"\n".to_owned(),
        "x: \"a b\"\n".to_owned(),
    ] {
        assert_eq!(details(&source), ["annotation"], "{source}");
    }
}

#[test]
fn a_run_time_write_and_a_string_variable_are_sites() {
    for source in [
        "class K: ...\nK.__annotations__ = {'x': 'int'}\n",
        "def f(): ...\nf.__annotations__['x'] = 'int'\n",
        "K.__annotations__.update(x='int')\n",
        "s = \"__import__('a.b')\"\nclass K:\n    x: s\n",
        "s = 'a' + 'b'\nclass K:\n    x: s\n",
        "J = \"list[J]\"\ndef f(x: J): ...\n",
        "J = \"list[Ｊ]\"\ndef f(x: J): ...\n",
        "class C:\n    s = \"list[C.s]\"\nclass K:\n    x: C.s\n",
        "J = \"list['J']\"\ndef f(x: J): ...\n",
        "A = \"B\"\nB = \"A\"\ndef f(x: A): ...\n",
        "A = \"B\"\nB = \"__import__('a.b')\"\ndef f(x: A): ...\n",
    ] {
        assert!(!details(source).is_empty(), "{source}");
    }
}

#[test]
fn a_read_of_annotations_and_a_name_without_a_string_are_no_site() {
    for source in [
        "class K: ...\nprint(K.__annotations__)\n",
        "s = 'int'\nclass K:\n    x: s\n",
        "class A: ...\nclass K:\n    x: A\n",
    ] {
        assert_eq!(details(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn many_equal_texts_of_one_name_cost_no_more_than_one() {
    let source = format!("{}class K:\n    x: s\n", "s = 'int'\n".repeat(3000));
    assert_eq!(details(&source), Vec::<String>::new());
    let distinct: String = (0..40).map(|n| format!("s = 'int{n}'\n")).collect();
    assert!(!details(&format!("{distinct}class K:\n    x: s\n")).is_empty());
}

#[test]
fn a_name_with_many_different_texts_stops_collecting() {
    let many: String = (0..40_000).map(|n| format!("s = 'int{n}'\n")).collect();
    let start = std::time::Instant::now();
    assert!(!details(&format!("{many}class K:\n    x: s\n")).is_empty());
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn a_call_that_evaluates_annotations_is_a_site_and_the_annotations_are_none() {
    for source in [
        "import typing\ntyping.get_type_hints(K)\n",
        "from typing import get_type_hints as hints\nhints(K)\n",
        "import typing_extensions as te\nte.get_type_hints(K)\n",
        "import typing\ntyping.ForwardRef('int')._evaluate({}, {}, frozenset())\n",
        "import inspect\ninspect.signature(f, eval_str=True)\n",
        "import inspect as i\ni.get_annotations(f, eval_str=flag)\n",
        "import annotationlib\nannotationlib.get_annotations(f, eval_str=True)\n",
        "import inspect\ninspect.get_annotations(f, **{'eval_str': True})\n",
        "import typing\ntyping.ForwardRef._evaluate(r, {}, {})\n",
        "box.ref._evaluate({}, {})\n",
        "import inspect\nread = inspect.get_annotations\nread(f, eval_str=True)\n",
        "import inspect\ninspect.Signature.from_callable(f, eval_str=True)\n",
        "from inspect import signature\nsignature(f, eval_str=True)\n",
    ] {
        assert!(!details(source).is_empty(), "{source}");
    }
}

#[test]
fn a_call_without_evaluation_and_a_module_without_an_evaluator_are_no_site() {
    for source in [
        "def signature(f, eval_str=True): ...\nsignature(f, eval_str=True)\n",
        "class K:\n    x: 'int'\n    y: int\n",
        "s = 'int'\nclass K:\n    x: s\n",
        "class K: ...\nprint(K.__annotations__)\n",
    ] {
        assert_eq!(details(source), Vec::<String>::new(), "{source}");
    }
}

/// A literal anchor is an import edge to its package and no window (AD-2231).
#[test]
fn written_resources_keep_the_edges_and_a_literal_anchor_is_an_edge() {
    use crate::survey::targets::tests::surveyed;
    for (files, typ) in [
        ("files", "Traversable"),
        ("files as lookup", "Traversable as T"),
    ] {
        let local = |s: &str| s.split_whitespace().last().unwrap().to_owned();
        let source = format!("from importlib.resources import {files}\nfrom importlib.resources.abc import {typ}\ndef f() -> {}:\n    return {}('app').joinpath('demos')\n", local(typ), local(files));
        let found = surveyed(&[("src/app/__init__.py", ""), ("src/app/client.py", &source)]);
        for symbol in ["files", "Traversable"] {
            assert!(
                found
                    .imports
                    .iter()
                    .any(|r| r.payload().data().symbol.as_deref() == Some(symbol)),
                "{symbol}"
            );
        }
        assert!(found.imports.iter().any(|r| {
            let data = r.payload().data();
            data.target_module.as_str() == "app" && data.symbol.is_none()
        }));
        let sites: Vec<_> = found
            .unknowns
            .iter()
            .filter(|r| r.payload().data().runtime_hazard)
            .collect();
        assert!(sites.is_empty(), "{source}");
    }
}

#[test]
fn uncertain_resource_bindings_and_executable_annotations_stay_open() {
    use crate::survey::targets::tests::surveyed;
    for (source, line) in [
        ("from importlib.resources.abc import Traversable as T\nT = other\ndef f() -> T: pass\n", 1),
        ("from importlib.resources.abc import Traversable as T\nfrom other import *\ndef f() -> T: pass\n", 1),
        ("from importlib.resources.abc import Traversable as T\ndef f() -> T(): pass\n", 2),
        ("from importlib.resources.abc import Traversable as T\ndef f() -> T.attr: pass\n", 2),
        ("from importlib.resources import files\nfiles = other\nfiles(name)\n", 1),
        ("from importlib.resources import files\ncallback = files\n", 2),
        ("if flag:\n    from importlib.resources import files\n", 2),
        ("from importlib import import_module\nimport_module(name)\n", 2),
    ] {
        let found = surveyed(&[("src/app/__init__.py", ""), ("src/app/client.py", source)]);
        assert!(found.unknowns.iter().any(|r| r.payload().data().runtime_hazard && r.payload().data().line == Some(line)), "{source}");
    }
}

#[test]
fn an_unrelated_member_is_not_a_reexport_but_a_written_import_can_expose_the_lookup() {
    use crate::survey::targets::tests::surveyed;
    for path in ["src/app/client.py", "scripts/run.py"] {
        for (consumer, held) in [
            ("from app.provider import other\nother.files('x')\n", false),
            (
                "from app.provider import files\nfiles(package_name)\n",
                true,
            ),
            ("from app import provider\nprovider.files(name)\n", true),
            ("other.files('x')\n", false),
            ("from app.provider import files as load\nload(name)\n", true),
            ("import app.provider as p\np.files(name)\n", true),
            ("from app.provider import *\nfiles(name)\n", true),
        ] {
            let found = surveyed(&[
                ("src/app/__init__.py", ""),
                (
                    "src/app/provider.py",
                    "from importlib.resources import files\n",
                ),
                (path, consumer),
            ]);
            let windows: Vec<_> = found
                .unknowns
                .iter()
                .filter(|r| r.payload().data().runtime_hazard)
                .collect();
            assert_eq!(windows.len(), usize::from(held), "{path}: {consumer}");
            assert!(windows
                .iter()
                .all(|r| r.payload().data().file.as_deref() == Some("src/app/provider.py")));
        }
    }
}

#[test]
fn a_python_write_and_a_metadata_call_do_not_claim_a_loader() {
    use crate::survey::targets::tests::{reasons, surveyed};
    let found = surveyed(&[("src/app/__init__.py", ""),
        ("src/app/client.py", "from importlib.metadata import version, PackageNotFoundError\nimport inspect\ninspect.getattr_static(cls, '__init__')\nx = version('app')\nobject.__setattr__(x, 'name', value)\nimport importlib\nimportlib.import_module(name)\n")]);
    let facts = reasons(&found);
    for expected in [
        "python_runtime: importlib.metadata.version",
        "python_runtime: importlib.metadata.PackageNotFoundError",
        "python_runtime: getattr_static",
        "python_runtime: __setattr__",
        "dynamic_import: import_module",
    ] {
        assert_eq!(
            facts.iter().filter(|s| *s == expected).count(),
            1,
            "{facts:?}"
        );
    }
}
