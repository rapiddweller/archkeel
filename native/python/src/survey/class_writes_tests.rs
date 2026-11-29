// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the fact that nothing replaces `typing.Any` (AD-880, AD-1640). A read of a namespace is
// no change; a store with a computed key, a store of `Any` or `typing`, and code that runs on a
// shared namespace stay changes.

use ruff_python_parser::parse_module;

use super::ClassWrites;

fn writes(source: &str) -> ClassWrites {
    let mut found = ClassWrites::default();
    found.add(&parse_module(source).unwrap().into_syntax());
    found
}

/// True when the source leaves `typing.Any` unchanged.
fn holds(source: &str) -> bool {
    writes(source).typing_unchanged()
}

#[test]
fn a_read_of_a_namespace_changes_nothing() {
    for source in [
        "value = X(**o.__dict__)\n",
        "value = {**o.__dict__}\n",
        "value = o.__dict__.get('k')\n",
        "value = o.__dict__['k']\n",
        "import sys\nvalue = 'bson' in sys.modules\n",
        "import sys\nvalue = 'x' not in sys.modules\n",
        "import sys\nvalue = sys.modules.get('numpy')\n",
        "for key, item in o.__dict__.items():\n    pass\n",
    ] {
        assert!(holds(source), "{source}");
    }
}

#[test]
fn a_store_with_a_literal_key_changes_that_name_only() {
    assert!(holds("import sys\nsys.modules['cx_Oracle'] = oracledb\n"));
    assert!(holds("vars(o)['field'] = 1\n"));
    for source in [
        "import sys\nsys.modules['typing'] = fake\n",
        "vars(typing)['Any'] = x\n",
        "globals()['Any'] = x\n",
    ] {
        assert!(!holds(source), "{source}");
    }
}

#[test]
fn a_store_with_a_computed_key_or_a_mutator_stays_a_change() {
    for source in [
        "import sys\nsys.modules[name] = fake\n",
        "vars(o)[key] = 1\n",
        "o.__dict__.update(other)\n",
        "f(o.__dict__)\n",
        "value = dict(o.__dict__)\n",
        "x = vars(typing)\n",
        "typing.Any = object\n",
        "setattr(typing, 'Any', x)\n",
    ] {
        assert!(!holds(source), "{source}");
    }
}

#[test]
fn a_runner_on_a_namespace_of_its_own_stores_nothing_and_a_shared_one_does() {
    // AD-1650: a mapping that the survey cannot name is the contract's claim (a declared site).
    for source in [
        "exec(code, {})\n",
        "value = eval(text, {'x': 1}, {})\n",
        "exec(code, globals={})\n",
        "value = eval(code, single_namespace(local))\n",
        "value = compile(text, 'f', 'eval')\n",
    ] {
        assert!(holds(source), "{source}");
    }
    for source in [
        "exec(code, globals())\n",
        "exec(code)\n",
        "exec(code, {**globals()})\n",
        "value = eval(text)\n",
        "g = compile\n",
        "run = exec\n",
    ] {
        assert!(!holds(source), "{source}");
    }
}
