// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Own-state and hidden-rebind cases of the write scope. Sibling of `uses_scope_tests.rs`.

use crate::survey::targets::tests::surveyed;

#[test]
fn a_base_needs_evidence_for_the_store_not_only_a_visible_name() {
    for (base, members, field, held) in [
        ("object", "", "x", false),
        ("Exception", "", "x", false),
        ("ValueError", "", "x", false),
        ("Exception", "", "args", true),
        ("ValueError", "", "__cause__", true),
        ("OSError", "", "filename", true),
        ("Unknown", "", "x", true),
        ("Exception", "    __slots__ = ('other',)\n", "x", true),
        (
            "ValueError",
            "    @property\n    def x(self): return 1\n",
            "x",
            true,
        ),
        ("Exception, ValueError", "", "x", true),
    ] {
        let writer = format!(
            "class C({base}):\n{members}    def put(self, value):\n        self.{field} = value\n"
        );
        let found = surveyed(&[("src/app/writer.py", &writer)]);
        let line = i64::try_from(writer.lines().count()).unwrap();
        assert_eq!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/writer.py")
                    && data.line == Some(line)
                    && data.runtime_site.is_some()
            }),
            held,
            "{writer}"
        );
    }
}

#[test]
fn a_project_base_can_intercept_a_write_in_a_child() {
    for (source, binding, bases) in [
        (
            "class B:\n    def __setattr__(self, k, v): pass",
            "from app.lib import B",
            "B",
        ),
        (
            "class B:\n    @property\n    def x(self): return 1",
            "from app.lib import B",
            "B",
        ),
        (
            "class B:\n    __slots__ = ('other',)",
            "from app.lib import B",
            "B",
        ),
        (
            "class Meta(type): pass\nclass B(metaclass=Meta): pass",
            "from app.lib import B",
            "B",
        ),
        ("class B: pass", "from app.lib import B\nB = other", "B"),
        (
            "class B: pass\nclass L(B): pass\nclass R(B): pass",
            "from app.lib import L, R",
            "L, R",
        ),
        (
            "def __getattr__(name): return type(name, (), {})",
            "from app.lib import B",
            "B",
        ),
        (
            "class B:\n    def __init_subclass__(cls): cls.x = property(int)",
            "from app.lib import B",
            "B",
        ),
    ] {
        let writer =
            format!("{binding}\nclass C({bases}):\n    def put(self):\n        self.x = 1\n");
        let line = i64::try_from(writer.lines().count()).unwrap();
        let found = surveyed(&[("src/app/lib.py", source), ("src/app/writer.py", &writer)]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/writer.py")
                    && data.line == Some(line)
                    && data.runtime_site.is_some()
            }),
            "{source} / {writer}"
        );
    }
}

/// True when the last attribute write of the text (`x.name ...`) is a window: the gap sits on
/// that line, so a gap on another line cannot stand in for it.
fn writer_window(writer: &str) -> bool {
    let at = writer.rfind(".x ").expect("a write on the attribute x");
    let line = i64::try_from(writer[..at].matches('\n').count() + 1).unwrap();
    let found = surveyed(&[
        ("src/app/lib.py", "class Store: pass\n"),
        ("src/app/writer.py", writer),
    ]);
    found.unknowns.iter().any(|gap| {
        let data = gap.payload().data();
        (gap.title.contains("module namespace can change")
            || gap.title.contains("own-state not proven"))
            && data.file.as_deref() == Some("src/app/writer.py")
            && data.line == Some(line)
    })
}

// AD-3647: a write on a fresh instance of a plain class of the module is its own state.
#[test]
fn a_write_on_a_fresh_local_instance_is_own_state() {
    let head =
        "from app.lib import Store\nclass Local:\n    def __init__(self):\n        self.x = 0\n";
    for (tail, expected) in [
        ("def f():\n    box = Local()\n    box.x = 1\n", false),
        // Counter-examples: each keeps the write open.
        ("def f(box):\n    box.x = 1\n", true),
        ("def f():\n    box = Store()\n    box.x = 1\n", true),
        ("def f():\n    box = make()\n    box.x = 1\n", true),
        ("def f():\n    box = Local()\n    box = Store()\n    box.x = 1\n", true),
        ("def f():\n    box = Local()\n    del box\n    box.x = 1\n", true),
        ("def f():\n    box = Local()\n    box += 1\n    box.x = 1\n", true),
        ("def f():\n    box = Local()\n    (box := Store())\n    box.x = 1\n", true),
        ("def f():\n    box = Local()\n    for box in [Store()]: pass\n    box.x = 1\n", true),
        (
            "def f():\n    box = Local()\n    def g():\n        nonlocal box\n        box = Store()\n    g()\n    box.x = 1\n",
            true,
        ),
        // The write sits in a nested scope: the receiver is a closure variable.
        ("def f():\n    box = Local()\n    def g():\n        box.x = 1\n    g()\n", true),
        ("def f():\n    box = Local()\n    return [0 for box.x in [1]]\n", true),
        ("box = Local()\nbox.x = 1\n", true),
        ("def f():\n    global box\n    box = Local()\n    box.x = 1\n", true),
        // The class name is shadowed in the function.
        ("def f(Local):\n    box = Local()\n    box.x = 1\n", true),
        ("def f():\n    Local = Store\n    box = Local()\n    box.x = 1\n", true),
    ] {
        let writer = format!("{head}{tail}");
        assert_eq!(writer_window(&writer), expected, "{writer}");
    }
}

#[test]
fn a_class_with_a_hook_or_a_foreign_base_keeps_the_write_on_its_instance_open() {
    let local = "def f():\n    box = Local()\n    box.x = 1\n";
    for (class, extra) in [
        // `__new__` can return an object of another class.
        (
            "class Local:\n    def __new__(cls):\n        return Store()\n",
            "",
        ),
        (
            "class Local:\n    pass\n",
            "Local.__new__ = lambda cls: Store()\n",
        ),
        (
            "class Local:\n    pass\n",
            "Local.__setattr__ = Store.__setattr__\n",
        ),
        ("class Local:\n    pass\n", "Local.__bases__ = (Store,)\n"),
        ("class Local:\n    def __setattr__(self, k, v): pass\n", ""),
        ("class Local(Store): pass\n", ""),
        ("class Local(metaclass=Store): pass\n", ""),
        ("@Store\nclass Local: pass\n", ""),
        // A class attribute that another module computes can be a descriptor.
        ("class Local:\n    x = Store()\n", ""),
        ("class Local:\n    x = Store\n", ""),
        (
            "class Local:\n    @property\n    def x(self): return 1\n",
            "",
        ),
        // A constructible class with a class that is not.
        ("class Hooked(Store): pass\nclass Local(Hooked): pass\n", ""),
    ] {
        let writer = format!("from app.lib import Store\n{class}{extra}{local}");
        assert!(writer_window(&writer), "{writer}");
    }
    // The same classes keep the write open when a store of the instance changes its class.
    let writer = "from app.lib import Store\nclass Local: pass\ndef f():\n    box = Local()\n    box.__class__ = Store\n    box.x = 1\n";
    assert!(writer_window(writer), "{writer}");
    let writer = "from app.lib import Store\nclass Local: pass\ndef f():\n    setattr(Local, '__new__', Store)\n    box = Local()\n    box.x = 1\n";
    assert!(writer_window(writer), "{writer}");
}

// The own state of `self` is the same rule that the fresh instance follows: a foreign base or an
// alias of the receiver keeps the window (counter-examples for AD-3647).
#[test]
fn a_foreign_receiver_in_a_method_keeps_the_window() {
    for writer in [
        "from app.lib import Store\nclass Local(Store):\n    def f(self):\n        self.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def f(self):\n        self = Store()\n        self.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def f(self, other):\n        other.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def f(self):\n        other = Store()\n        other.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def __new__(cls):\n        obj = Store()\n        obj.x = 1\n        return obj\n",
    ] {
        assert!(writer_window(writer), "{writer}");
    }
}

// The class or the receiver can be replaced without a visible store (AD-3647).
#[test]
fn a_hidden_rebind_of_the_class_or_the_receiver_keeps_the_write_open() {
    let head = "from app.lib import Store\nclass Local: pass\n";
    let write = "def f():\n    box = Local()\n    box.x = 1\n";
    for (before, after) in [
        // A namespace store replaces the class name.
        ("", "globals()[\"Local\"] = Store\n"),
        ("", "vars()[\"Local\"] = Store\n"),
        ("", "exec(\"Local = Store\")\n"),
        (
            "",
            "import sys\nsys.modules[__name__].__dict__[\"Local\"] = Store\n",
        ),
    ] {
        let writer = format!("{head}{before}{write}{after}");
        assert!(writer_window(&writer), "{writer}");
    }
    // A default or an annotation of a method runs in the class body: `x` becomes a class
    // attribute that another module computes.
    for method in [
        "def m(self, v=(x := Store())): pass",
        "def m(self, *, v=(x := Store())): pass",
    ] {
        let writer = format!("from app.lib import Store\nclass Local:\n    {method}\n{write}");
        assert!(writer_window(&writer), "{writer}");
    }
    // Inside a class, `__box` and `_C__box` are one local.
    for body in [
        "__box = Local()\n        _C__box = Store()\n        __box.x = 1\n",
        "_C__box = Local()\n        __box = Store()\n        _C__box.x = 1\n",
        "__box = Local()\n        __box.x = 1\n",
    ] {
        let writer = format!("{head}class C:\n    def m(self):\n        {body}");
        assert!(writer_window(&writer), "{writer}");
    }
}

// The collector already refuses a module whose annotation binds a name: the class stays unread.
#[test]
fn an_annotation_that_binds_a_class_attribute_is_not_analyzed() {
    for method in [
        "def m(self, v: (x := Store())): pass",
        "def m(self) -> (x := Store()): pass",
    ] {
        let writer = format!(
            "from app.lib import Store\nclass Local:\n    {method}\ndef f():\n    box = Local()\n    box.x = 1\n"
        );
        let found = surveyed(&[
            ("src/app/lib.py", "class Store: pass\n"),
            ("src/app/writer.py", &writer),
        ]);
        assert!(
            found
                .unknowns
                .iter()
                .any(|gap| gap.title.contains("could not be analyzed")),
            "{writer}"
        );
    }
}
