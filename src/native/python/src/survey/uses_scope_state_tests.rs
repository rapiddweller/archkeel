// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Own-state and hidden-rebind cases of the write scope. Sibling of `uses_scope_tests.rs`.

use crate::survey::targets::tests::surveyed;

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
        "from third_party import Store\nclass Local(Store):\n    def f(self):\n        self.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def f(self):\n        self = Store()\n        self.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def f(self, other):\n        other.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def f(self):\n        other = Store()\n        other.x = 1\n",
        "from app.lib import Store\nclass Local:\n    def __new__(cls):\n        obj = Store()\n        obj.x = 1\n        return obj\n",
    ] {
        assert!(writer_window(writer), "{writer}");
    }
}

#[test]
fn incomplete_subclass_inventory_blocks_even_a_plain_chain() {
    let writer =
        "from app.lib import Base\nclass Child(Base):\n    def write(self): self.x = 1\nChild()\n";
    for (path, code) in [
        ("src/app/client.py", "Alias = object\nclass D(Alias): pass"),
        (
            "src/app/client.py",
            "def choose(): return object\nclass D(choose()): pass",
        ),
        (
            "scripts/client.py",
            "from app.lib import Base\nclass D(Base): pass",
        ),
    ] {
        let found = surveyed(&[
            ("src/app/lib.py", "class Base: pass\n"),
            ("src/app/writer.py", writer),
            (path, code),
        ]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.file.as_deref() == Some("src/app/writer.py")
                    && data.line == Some(3)
                    && gap.title.contains("own-state not proven")
            }),
            "{path}: {code}"
        );
    }
}

#[test]
fn an_assigned_constructor_can_extract_the_child_method() {
    let found = surveyed(&[
        ("src/app/other.py", "class Other:\n    def __setattr__(self, k, v): raise RuntimeError\ndef initialize(obj): obj.write.__func__(Other())\n"),
        ("src/app/base.py", "from app.other import initialize\nclass Base:\n    __init__ = initialize\n"),
        ("src/app/writer.py", "from app.base import Base\nclass Child(Base):\n    def write(self): self.x = 1\nChild()\n"),
    ]);
    assert!(found.unknowns.iter().any(|gap| {
        let data = gap.payload().data();
        data.file.as_deref() == Some("src/app/writer.py")
            && data.line == Some(3)
            && gap.title.contains("own-state not proven")
    }));
}

#[test]
fn inherited_code_can_call_a_child_method_on_a_foreign_receiver() {
    let other = "class Other:\n    def __setattr__(self, k, v): raise RuntimeError\n";
    for (body, open) in [
        ("self.write.__func__(Other())", true),
        ("f = self.write; f.__func__(Other())", true),
        ("type(self).write(Other())", true),
        ("send(self.write)", true),
        ("send(self)", true),
        ("super().__getattribute__('write').__func__(Other())", true),
        ("self.ready = True", false),
        ("self.write()", false),
    ] {
        let base =
            format!("from app.other import Other\nclass Base:\n    def __init__(self): {body}\n");
        for parent in ["Base", "Middle"] {
            let writer = format!("from app.base import Base\nclass Middle(Base): pass\nclass Child({parent}):\n    def write(self): self.x = 1\nChild()\n");
            let found = surveyed(&[
                ("src/app/other.py", other),
                ("src/app/base.py", &base),
                ("src/app/writer.py", &writer),
            ]);
            assert_eq!(
                found.unknowns.iter().any(|gap| {
                    let data = gap.payload().data();
                    data.file.as_deref() == Some("src/app/writer.py")
                        && data.line == Some(4)
                        && gap.title.contains("own-state not proven")
                }),
                open,
                "{parent}: {body}"
            );
        }
    }
}

#[test]
fn a_patch_of_a_scanned_base_in_another_module_blocks_the_store_proof() {
    for patch in [
        "Alias.x = Descriptor()",
        "setattr(Alias, 'x', Descriptor())",
        "import builtins as b\nb.setattr(Alias, 'x', Descriptor())",
        "put = object.__setattr__\nput(Alias, 'x', Descriptor())",
        "put = type.__setattr__\nput(Alias, 'x', Descriptor())",
        "from builtins import setattr as put\nput(Alias, 'x', Descriptor())",
    ] {
        let client = format!("from app.lib import Base as Alias\nclass Descriptor:\n    def __set__(self, obj, value): raise RuntimeError\n{patch}\n");
        let found = surveyed(&[
            ("src/app/lib.py", "class Base: pass\n"),
            ("src/app/client.py", &client),
            (
                "src/app/writer.py",
                "from app.lib import Base\nclass Child(Base):\n    def write(self): self.x = 1\n",
            ),
        ]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.file.as_deref() == Some("src/app/writer.py") && data.line == Some(3)
            }),
            "{patch}"
        );
    }
}

#[test]
fn check_every_base_and_the_written_attribute() {
    for (base, middle, leaf, open) in [
        (
            "pass",
            "class Left(Base): pass\nclass Right(Base): pass",
            "Left, Right",
            false,
        ),
        (
            "def __setattr__(self, k, v): pass",
            "class Mid(Base): pass",
            "Mid",
            true,
        ),
        ("def __delattr__(self, k): pass", "", "Base", true),
        ("def __getattribute__(self, k): pass", "", "Base", true),
        ("@property\n    def x(self): return 1", "", "Base", true),
        ("__slots__ = ('x',)", "", "Base", true),
        ("__slots__ = ('other',)", "", "Base", true),
        ("x = descriptor()", "", "Base", true),
        ("pass", "Base = unknown", "Base", true),
        ("pass", "class Mid(Mid): pass", "Mid", true),
        ("pass", "", "Missing", true),
    ] {
        let lib = format!("class Original:\n    {base}\n");
        let writer = format!("from app.api import Public as Base\n{middle}\nclass Child({leaf}):\n    def write(self):\n        self.x = 1\n");
        let found = surveyed(&[
            ("src/app/lib.py", &lib),
            ("src/app/api.py", "from app.lib import Original as Public\n"),
            ("src/app/writer.py", &writer),
        ]);
        assert_eq!(
            found
                .unknowns
                .iter()
                .any(
                    |gap| gap.payload().data().file.as_deref() == Some("src/app/writer.py")
                        && gap.payload().data().line
                            == Some(i64::try_from(writer.lines().count()).unwrap())
                ),
            open,
            "{lib}{writer}"
        );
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
