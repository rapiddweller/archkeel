// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Check which written operations may change the observed names.

use ruff_python_parser::parse_module;

use super::ClassWrites;

fn writes(source: &str) -> ClassWrites {
    let mut found = ClassWrites::default();
    found.add(&parse_module(source).unwrap().into_syntax());
    found
}

/// True when the source shows no change to these names.
fn holds(source: &str) -> bool {
    let found = writes(source);
    !found.opens_namespace() && !found.can_write("Any") && !found.can_write("typing")
}

#[test]
fn a_read_of_a_namespace_changes_nothing() {
    for source in [
        "import re\npattern = re.compile('x')\n",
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
fn eval_and_exec_on_a_fresh_namespace_store_nothing_and_a_shared_one_does() {
    for source in [
        "exec(code, {})\n",
        "value = eval(text, {'x': 1}, {})\n",
        "exec(code, globals={})\n",
    ] {
        assert!(holds(source), "{source}");
    }
    for source in [
        "exec(code, globals())\n",
        "exec(code)\n",
        "exec(code, {**globals()})\n",
        "exec(code, namespace)\n",
        "value = eval(text)\n",
        "g = compile\n",
        "run = exec\n",
    ] {
        assert!(!holds(source), "{source}");
    }
}

#[test]
fn returning_an_instance_does_not_expose_the_class_but_a_projection_can() {
    for (body, exposed) in [
        ("receiver[Page]", true),
        ("list[Page]", false),
        ("return Page()", false),
        ("return mod.Page()", false),
        ("return Page().__class__", true),
        ("p = Page(); return p.__class__", true),
        ("p = mod.Page(); return p", false),
    ] {
        let mut found = ClassWrites::default();
        let module = crate::test_module(&format!("def get(): {body}"), 12);
        found.add_module(
            &module.tree,
            Some((&module, &super::Binders::of(&module.tree))),
        );
        found.receivers.propagate();
        assert_eq!(found.mutates("Page"), exposed, "{body}");
    }
}

#[test]
fn a_written_owner_does_not_prove_a_stable_inventory() {
    for (body, written) in [
        ("Local.read = Page.read", true),
        ("page = Page(); save(page)", true),
        ("alias = Page; save(alias)", false),
        ("alias = Page; alias.read = other", false),
        ("page = Page(); save(page.__class__)", false),
        ("page = make(); save(page.__class__)", false),
    ] {
        let module = crate::test_module(&format!("def make(): return Page()\n{body}"), 12);
        let mut writes = ClassWrites::default();
        writes.add_module(
            &module.tree,
            Some((&module, &super::Binders::of(&module.tree))),
        );
        writes.receivers.propagate();
        assert_eq!(writes.written_owner("Page"), written, "{body}");
        assert!(!writes.stable_owner("Page"), "{body}");
    }
}

#[test]
fn projected_writes_follow_cycles_and_stay_with_the_requested_name() {
    let module = crate::test_module(
        "a = project(Page)\nb = a\na = b\nchange(b, 'read')\nchange(project(Book), 'save')",
        12,
    );
    let mut writes = ClassWrites::default();
    writes.add_module(
        &module.tree,
        Some((&module, &super::Binders::of(&module.tree))),
    );
    writes.receivers.propagate();

    assert!(!writes.projected_write("shop.Book", "read"));
    assert!(writes.projected_write("shop.Page", "read"));
    assert!(!writes.projected_write("shop.Page", "save"));
    assert!(writes.projected_write("shop.Book", "save"));
    assert!(!writes.projected_write("shop.Page", "other"));
}

#[test]
fn a_computed_member_can_replace_any_name_on_its_receiver() {
    let module = crate::test_module("value = project(Page)\nchange(value, key)", 12);
    let mut writes = ClassWrites::default();
    writes.add_module(
        &module.tree,
        Some((&module, &super::Binders::of(&module.tree))),
    );
    writes.receivers.propagate();

    assert!(writes.projected_write("shop.Page", "read"));
    assert!(writes.projected_write("shop.Page", "save"));
    assert!(!writes.projected_write("shop.Book", "read"));
}
