// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::survey::targets::tests::surveyed;

#[test]
fn import_and_local_bindings_are_decided_in_the_write_scope() {
    // AD-2260: a parameter or loop target does not show its runtime value.
    for (writer, expected) in [
        ("from app.lib import Store as item\nitem.page = 1\n", true),
        // The first parameter of a method of a bounded class is the instance, even when the module
        // imports a name `self` (AD-2260 rule 10, own state): the write is decided, no window.
        ("from app.lib import Store as self\nclass Local:\n    def __init__(self):\n        self.x = 1\n", false),
        // A base from another module keeps the receiver open: the write can reach the base.
        (
            "from app.lib import Store as self, Store\nclass Local(Store):\n    def __init__(self):\n        self.x = 1\n",
            true,
        ),
        ("from app.lib import Store as item\ndef f(item):\n    item.x = 1\n", true),
        ("from app.lib import Store as item\nclass item: pass\nitem.x = 1\n", true),
        ("from app.lib import Store as item\ndef item(): pass\nitem.x = 1\n", true),
        ("from app.lib import Store as item\n[0 for item in values for item.x in values]\n", true),
    ] {
        let found = surveyed(&[
            ("src/app/lib.py", "class Store: pass\n"),
            ("src/app/writer.py", writer),
        ]);
        let writer_window = found.unknowns.iter().any(|gap| {
            (gap.title.contains("module namespace can change")
                || gap.title.contains("own-state not proven"))
                && gap.data.data().file.as_deref() == Some("src/app/writer.py")
        });
        assert_eq!(writer_window, expected, "{writer}");
    }
}

#[test]
fn a_second_assignment_keeps_the_window_at_the_write() {
    let found = surveyed(&[
        ("src/app/lib.py", "class Store: pass\n"),
        (
            "src/app/writer.py",
            "from app.lib import Store as K\nC2 = K\nC3 = C2\nC3.page = lambda self: 7\n",
        ),
    ]);
    assert!(found.unknowns.iter().any(|gap| {
        let data = gap.data.data();
        data.runtime_hazard
            && data.file.as_deref() == Some("src/app/writer.py")
            && data.line == Some(4)
    }));
}

#[test]
fn another_binding_or_a_decorator_opens_a_local_definition() {
    for (binding, expected) in [
        ("", false),
        ("Local = Store\n", true),
        ("for Local in [Store]: pass\n", true),
        ("(Local := Store)\n", true),
        ("[(Local := Store) for _ in [0]]\n", true),
        ("with source as Local: pass\n", true),
        ("try: pass\nexcept Exception as Local: pass\n", true),
        ("import app.lib as Local\n", true),
        ("del Local\n", true),
        ("Local += Store\n", true),
        ("class Local: pass\n", true),
    ] {
        let writer =
            format!("from app.lib import Store\nclass Local: pass\n{binding}Local.page = 7\n");
        let line = i64::try_from(writer.lines().count()).unwrap();
        let found = surveyed(&[
            ("src/app/lib.py", "class Store: pass\n"),
            ("src/app/writer.py", &writer),
        ]);
        assert_eq!(
            found.unknowns.iter().any(|gap| {
                let data = gap.data.data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/writer.py")
                    && data.line == Some(line)
            }),
            expected,
            "{binding}"
        );
    }
    for definition in [
        "@redirect\nclass Local: pass\n",
        "@redirect\ndef Local(): pass\n",
    ] {
        let writer = format!("{definition}Local.page = 7\n");
        let found = surveyed(&[("src/app/writer.py", &writer)]);
        assert!(
            found
                .unknowns
                .iter()
                .any(|gap| gap.data.data().runtime_hazard),
            "{definition}"
        );
    }
}

#[test]
fn a_global_or_nonlocal_declaration_opens_the_receiver() {
    for writer in [
        "class Local: pass\ndef f():\n    global Local\n    Local.page = 7\n",
        "def outer():\n    class Local: pass\n    def f():\n        nonlocal Local\n        Local.page = 7\n",
    ] {
        let found = surveyed(&[("src/app/writer.py", writer)]);
        assert!(found.unknowns.iter().any(|gap| gap.data.data().runtime_hazard), "{writer}");
    }
}

#[test]
fn class_construction_must_not_hide_a_metaclass() {
    for (definition, expected) in [
        ("class Local: pass\n", false),
        ("class Local(object): pass\n", false),
        ("object = Other\nclass Local(object): pass\n", true),
        ("class Local(metaclass=Meta): pass\n", true),
        (
            "class Base(metaclass=Meta): pass\nclass Local(Base): pass\n",
            true,
        ),
        // A written base stays open even when the base is a plain local class.
        ("class Other: pass\nclass Local(Other): pass\n", true),
    ] {
        let writer = format!("{definition}Local.page = 7\n");
        let line = i64::try_from(writer.lines().count()).unwrap();
        let found = surveyed(&[("src/app/writer.py", &writer)]);
        assert_eq!(
            found.unknowns.iter().any(|gap| {
                let data = gap.data.data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/writer.py")
                    && data.line == Some(line)
            }),
            expected,
            "{definition}"
        );
    }
}

#[test]
fn same_spelling_does_not_make_two_classes_one_identity() {
    let owner = "class Processor:\n    def put(self):\n        self.item = 1\n";
    for (consumer, held) in [
        ("class Processor: pass\nProcessor()\n", false),
        (
            "from app.owner import Processor\nProcessor.put(other)\n",
            true,
        ),
        (
            "import app.owner as mod\nclass Processor: pass\nmod.Processor.put(other)\n",
            true,
        ),
        (
            "class Processor: pass\nProcessor = other\nProcessor()\n",
            true,
        ),
    ] {
        let found = surveyed(&[("src/app/owner.py", owner), ("src/app/client.py", consumer)]);
        assert_eq!(
            found.unknowns.iter().any(|gap| {
                let data = gap.data.data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/owner.py")
                    && data.line == Some(3)
            }),
            held,
            "{consumer}"
        );
    }
}
