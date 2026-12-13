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

#[test]
fn only_a_proven_direct_construction_preserves_the_initializer_write() {
    let owner = "class C:\n    def __init__(self):\n        self.item = 1\n";
    for (definition, client, extra, held) in [
        (owner, "C()", "", false),
        (owner, "C()\nimport app.third", "", true),
        (
            owner,
            "C()\nfrom app.third import manager\nwith manager: pass",
            "manager = object()",
            true,
        ),
        (owner, "C()\ndef f(): pass\nmanager + f", "", true),
        (owner, "C.__init__(other)", "", true),
        (owner, "C.method(other)", "", true),
        (owner, "take(C())", "", true),
        (owner, "C()\ngetattr(C, name)", "", true),
        (owner, "C = other\nC()", "", true),
        (owner, "C()", "x = (", true),
        (
            owner,
            "C()",
            "import app.client as m\ngetattr(m, 'C').__init__(other)",
            true,
        ),
        (owner, "C()", "from app.client import *", true),
        (
            owner,
            "C()",
            "from app.owner import C\nC.method(other)",
            true,
        ),
        (
            "class C(Base):\n    def __init__(self):\n        self.item = 1\n",
            "C()",
            "",
            true,
        ),
        (
            "class C:\n    def __init__(self):\n        self.item = 1\n        save(self)\n",
            "C()",
            "",
            true,
        ),
    ] {
        let source = format!("from app.owner import C\n{client}\n");
        let found = surveyed(&[
            ("src/app/__init__.py", ""),
            ("src/app/owner.py", definition),
            ("src/app/client.py", &source),
            ("src/app/third.py", extra),
        ]);
        assert_eq!(
            found.unknowns.iter().any(|gap| {
                let data = gap.data.data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/owner.py")
                    && data.line == Some(3)
                    && data.runtime_site.is_some()
            }),
            held,
            "{definition} / {client} / {extra}"
        );
    }
}

#[test]
fn the_proof_tracks_a_binding_across_unrelated_declarations() {
    let owner = r#""Owner."

class Other: pass
class C:
    "A plain class."
    def __init__(self) -> None:
        "Initialize."
        self.item = 1
    def method(self):
        self.item = 2
def other():
    return Other()
"#;
    for (use_site, expected) in [
        ("C()", vec![]),
        ("C.method(other)", vec![8, 10]),
        ("C()\n    return C()", vec![8, 10]),
        ("C()\n    callback = C", vec![8, 10]),
        ("C()\n    C.__init__(other)", vec![8, 10]),
    ] {
        let client = format!(
            "\"Use.\"\nfrom app.owner import Other, C\ndef run():\n    {use_site}\nOther()\n"
        );
        let found = surveyed(&[
            ("src/app/__init__.py", ""),
            ("src/app/owner.py", owner),
            ("src/app/client.py", &client),
        ]);
        let mut lines: Vec<_> = found
            .unknowns
            .iter()
            .map(|gap| gap.data.data())
            .filter(|data| data.runtime_hazard && data.file.as_deref() == Some("src/app/owner.py"))
            .filter_map(|data| data.line)
            .collect();
        lines.sort_unstable();
        assert_eq!(lines, expected, "{use_site}");
    }
}

#[test]
fn construction_cannot_hide_a_second_route_to_the_receiver() {
    let owner = "class C:\n    def __init__(self):\n        self.item = 1\n";
    for route in [
        "from inspect import currentframe\nfrom operator import attrgetter, getitem\ncls = getitem(attrgetter('f_globals')(currentframe()), 'C')\nattrgetter('__init__')(cls)(other)",
        "from inspect import currentframe as frame\nfrom types import FrameType\nfrom operator import getitem\nmatch frame():\n    case FrameType(f_globals=ns):\n        match getitem(ns, 'C'):\n            case object(__init__=init): init(other)",
        "import app.owner as mod\nmod.__getattribute__('C').__init__(other)",
        "import app.owner as mod\nimport builtins\nbuiltins.getattr(mod,'C').__init__(other)",
        "def f(): pass\nf.__globals__['C'].__init__(other)",
        "from app import owner as mod\npass_on(mod)",
        "import app.owner as mod\npass_on(mod)",
        "import app.owner\npass_on(app)",
        "from app.owner import C as Alias\nAlias.__init__(other)",
        "from builtins import globals as ns\nns()['C'].__init__(other)",
        "import sys\nsys.modules['app.owner'].__dict__['C'].__init__(other)",
    ] {
        let client =
            format!("from app.owner import C\nC()\nclass Holder: pass\nother=Holder()\n{route}\n");
        let found = surveyed(&[
            ("src/app/__init__.py", ""),
            ("src/app/owner.py", owner),
            ("src/app/client.py", &client),
        ]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.data.data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/owner.py")
                    && data.line == Some(3)
                    && data.runtime_site.is_some()
            }),
            "{route}"
        );
    }
}

#[test]
fn a_third_module_can_reach_the_class_through_another_binding() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        (
            "src/app/owner.py",
            "class C:\n    def __init__(self):\n        self.item = 1\ndef f(): pass\n",
        ),
        ("src/app/client.py", "from app.owner import C\nC()\n"),
        (
            "src/app/other.py",
            "from app.owner import f\nclass Holder: pass\nf.__globals__['C'].__init__(Holder)\n",
        ),
    ]);
    assert!(found.unknowns.iter().any(|gap| {
        let data = gap.data.data();
        data.runtime_hazard
            && data.file.as_deref() == Some("src/app/owner.py")
            && data.line == Some(3)
    }));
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
        let data = gap.data.data();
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
