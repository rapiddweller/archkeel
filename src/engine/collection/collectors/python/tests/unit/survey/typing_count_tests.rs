// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::count;
use crate::survey::binders::Binders;

#[test]
fn annotation_count_reads_nested_types_but_not_metadata() {
    for (annotation, expected) in [
        ("list['object']", 1),
        ("list['Any']", 1),
        ("tuple['O', ...]", 1),
        ("\"A[int, 'Any or object']\"", 0),
        ("A[dict[str, 'object'], 'doc']", 1),
    ] {
        let source = format!(
            "from typing import Annotated as A, Any as O\ndef f(x: {annotation}) -> None: pass\n"
        );
        let module = crate::test_module(&source, 11);
        assert_eq!(
            count(&module, &Binders::of(&module.tree)).0,
            expected,
            "{annotation}"
        );
    }
}

#[test]
fn counts_missing_public_positions_and_written_untyped_annotations() {
    let module = crate::test_module(
        "def public(a, b: object) -> Any:\n    pass\ndef _private(x):\n    pass\n",
        11,
    );
    let binders = Binders::of(&module.tree);
    assert_eq!(count(&module, &binders).0, 3);
}

#[test]
fn counts_each_dynamic_call_and_the_private_access() {
    let module = crate::test_module("from typing import cast\ndef f(a: int) -> int:\n    getattr(a, 'x')\n    eval('1')\n    exec('x=1')\n    cast(int, a)\n    return a._hidden\n", 11);
    let binders = Binders::of(&module.tree);
    assert_eq!(count(&module, &binders), (4, 1));
}

#[test]
fn augmented_assignment_reads_the_private_attribute() {
    let module = crate::test_module("def f(a):\n    a._value += 1\n", 11);
    let binders = Binders::of(&module.tree);
    assert_eq!(count(&module, &binders).1, 1);
}

#[test]
fn a_plain_typing_module_import_identifies_cast() {
    let module = crate::test_module(
        "import typing as t\ndef f() -> int:\n    return t.cast(int, 1)\n",
        11,
    );
    let binders = Binders::of(&module.tree);
    assert_eq!(count(&module, &binders).0, 1);
}

#[test]
fn quoted_builtin_and_any_annotations_are_untyped() {
    let module = crate::test_module("def f(x: 'object') -> 'typing.Any':\n    pass\n", 11);
    let binders = Binders::of(&module.tree);
    assert_eq!(count(&module, &binders).0, 2);
}

#[test]
fn type_name_metadata_is_exempt_only_for_unbound_single_arg_type_call() {
    for (source, expected) in [
        ("def f(err):\n    return type(err).__name__\n", 0),
        (
            "def f(err):\n    return [type(err).__name__ for err in []]\n",
            0,
        ),
        ("f = lambda err: type(err).__name__\n", 0),
        ("f = lambda type=type(1).__name__: type\n", 0),
        (
            "def f(err):\n    return [type for type in [type(err).__name__]]\n",
            0,
        ),
        ("def f(err):\n    return err._state\n", 1),
        ("def f(err):\n    return err.__secret\n", 1),
        ("def f(err):\n    return err.__class__\n", 1),
        ("def f(err):\n    return type(err).__class__\n", 1),
        ("def f(err):\n    return type(err, (), {}).__name__\n", 1),
        ("def f(err):\n    return type(err, x=1).__name__\n", 1),
        ("def f(args):\n    return type(*args).__name__\n", 1),
        ("def f(type, err):\n    return type(err).__name__\n", 1),
        (
            "def type(x): return x\ndef f(err):\n    return type(err).__name__\n",
            1,
        ),
        (
            "from other import *\ndef f(err):\n    return type(err).__name__\n",
            1,
        ),
        (
            "from mod import type\ndef f(err):\n    return type(err).__name__\n",
            1,
        ),
        (
            "class type:\n    pass\ndef f(err):\n    return type(err).__name__\n",
            1,
        ),
        (
            "def f(items, err):\n    for type in items:\n        return type(err).__name__\n",
            1,
        ),
        ("f = lambda type, err: type(err).__name__\n", 1),
        (
            "def f(items, err):\n    return [type(err).__name__ for type in items]\n",
            1,
        ),
        (
            "def f(items, err):\n    return {type(err).__name__ for type in items}\n",
            1,
        ),
        (
            "def f(items, err):\n    return {type(err).__name__: 1 for type in items}\n",
            1,
        ),
        (
            "def f(items, err):\n    return (type(err).__name__ for type in items)\n",
            1,
        ),
        (
            "from other import factory\n\nclass C:\n    type = factory\n    def f(self, value=type(0).__name__):\n        pass\n",
            1,
        ),
        (
            "from other import factory\n\nclass Outer:\n    type = factory\n    class Inner(type(0).__name__):\n        pass\n",
            1,
        ),
        (
            "from other import factory\n\nclass C:\n    type = factory\n    @dec(type(0).__name__)\n    def f(self):\n        pass\n",
            1,
        ),
    ] {
        let module = crate::test_module(source, 11);
        let binders = Binders::of(&module.tree);
        assert_eq!(count(&module, &binders).1, expected, "{source}");
    }
}
