// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the model holds every module for an import-system gap (AD-564), and an outside one
// holds the edges of the whole scope (AD-2426). A key read of `sys.modules` or `sys.path` is no
// such site (AD-2087). A missing site is a false PASS, so each counter-example stays open.

use archkeel_facts::data::GapEffect;

use crate::survey::targets::tests::{reasons, surveyed};

/// The reasons of the gaps that can change the code of every module.
fn every_module(source: &str) -> Vec<String> {
    let found = surveyed(&[("src/app/__init__.py", ""), ("src/app/client.py", source)]);
    found
        .unknowns
        .iter()
        .filter(|gap| gap.payload().data().effect == Some(GapEffect::EveryModule))
        .filter_map(|gap| gap.payload().data().reason.clone())
        .collect()
}

#[test]
fn a_key_read_through_the_sole_import_of_sys_is_no_site() {
    for source in [
        "import sys\nok = \"x\" in sys.modules\n",
        "import sys\nok = \"x\" not in sys.modules\n",
        "import sys\n\ndef f(name):\n    return name in sys.modules\n",
        "import sys\nok = \"fastmcp\" not in sys.modules and \"uvicorn\" not in sys.modules\n",
        "import sys\nok = \"src\" in sys.path\n",
        "import sys\nfor name in sys.modules:\n    print(name)\n",
        "import sys\nfor entry in sys.path:\n    print(entry)\nelse:\n    pass\n",
        "import sys\nnames = [name for name in sys.modules if name.startswith(\"a\")]\n",
        "import sys\nnames = {name for name in sys.modules}\n",
        "import sys\nnames = {p: 1 for p in sys.path}\n",
        "import sys\nnames = [a for b in c for a in sys.path]\n",
        "import sys\nforbidden = (\"a\",)\nok = any(name.startswith(forbidden) for name in sys.modules)\n",
        "import sys\n\ndef f():\n    return [p for p in sys.path]\n",
    ] {
        assert_eq!(every_module(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn each_other_use_of_the_import_tables_stays_a_site() {
    for source in [
        // A use that hands out a module object, a finder or the table itself.
        "import sys\nm = sys.modules[\"x\"]\n",
        "import sys\nm = sys.modules.get(\"x\")\n",
        "import sys\nfor name, m in sys.modules.items():\n    pass\n",
        "import sys\nms = [m for m in sys.modules.values()]\n",
        "import sys\nok = \"x\" in sys.modules.keys()\n",
        "import sys\nmodules = sys.modules\nok = \"x\" in modules\n",
        "from sys import modules\nok = \"x\" in modules\n",
        "import sys\nok = \"x\" in sys.modules in sink\n",
        "import sys\nok = sys.path == other\n",
        "import sys\nf(sys.modules)\n",
        "import sys\nfor name in sys.modules:\n    sys.modules[name].f = None\n",
        "import sys\nms = [sys.modules[n] for n in sys.modules]\n",
        "import sys\nfor sys.path in values:\n    pass\n",
        // A receiver that is not the sole `import sys` binding.
        "import sys\nsys = other\nok = \"x\" in sys.modules\n",
        "import sys\n\ndef g():\n    global sys\n    sys = other\n\nok = \"x\" in sys.modules\n",
        "import sys\nfrom other import *\nok = \"x\" in sys.modules\n",
        "import sys as s\nok = \"x\" in s.modules\n",
        "import sys\nimport sys\nok = \"x\" in sys.modules\n",
        "ok = \"x\" in sys.modules\n",
        // A reflective read of the table and the tables of finders.
        "import sys\nok = \"x\" in vars(sys)[\"modules\"]\n",
        "import sys\nok = \"x\" in sys.__dict__[\"modules\"]\n",
        "import sys\nok = \"x\" in sys.meta_path\n",
        "import sys\nfor finder in sys.meta_path:\n    pass\n",
        "import sys\nok = \"x\" in sys.path_importer_cache\n",
        "import sys\n\nasync def f():\n    async for name in sys.modules:\n        pass\n",
    ] {
        assert!(!every_module(source).is_empty(), "{source}");
    }
}

/// #2087: the outside script of DATAMIMIC CE reads only keys, so it holds no edge of the scan. A
/// write through the table beside the same reads keeps the whole-scope hold.
#[test]
fn an_outside_key_read_holds_nothing_and_an_outside_write_still_does() {
    let held = |script: &str| {
        let found = surveyed(&[("src/app/__init__.py", ""), ("scripts/run.py", script)]);
        reasons(&found)
            .into_iter()
            .filter(|reason| reason.starts_with("outside_file_withholds_symbols"))
            .count()
    };
    let reads = "import sys\nimport app\nok = not any(n.startswith(\"a.\") for n in sys.modules)\n\
                 ok = \"fastmcp\" not in sys.modules\nfor entry in sys.path:\n    print(entry)\n";
    assert_eq!(held(reads), 0);
    assert_eq!(held(&format!("{reads}sys.modules[\"app\"].f = None\n")), 1);
}
