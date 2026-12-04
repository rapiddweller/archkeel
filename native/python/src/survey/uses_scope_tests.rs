// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::survey::targets::tests::surveyed;

#[test]
fn import_and_local_bindings_are_decided_in_the_write_scope() {
    // AD-2260: a parameter or loop target does not show its runtime value.
    for (writer, expected) in [
        ("from app.lib import Store as item\nitem.page = 1\n", true),
        ("from app.lib import Store as self\nclass Local:\n    def __init__(self):\n        self.x = 1\n", true),
        ("from app.lib import Store as item\ndef f(item):\n    item.x = 1\n", true),
        ("from app.lib import Store as item\nclass item: pass\nitem.x = 1\n", false),
        ("from app.lib import Store as item\ndef item(): pass\nitem.x = 1\n", false),
        ("from app.lib import Store as item\n[0 for item in values for item.x in values]\n", true),
    ] {
        let found = surveyed(&[
            ("src/app/lib.py", "class Store: pass\n"),
            ("src/app/writer.py", writer),
        ]);
        let writer_window = found.unknowns.iter().any(|gap| {
            gap.title.contains("module namespace can change")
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
