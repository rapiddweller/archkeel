// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A read of a re-exported module name is keyed by its receiver (AD-1540, #2142). The read is a
//! site unless the receiver is provably no module: `self` of a proven class, a local that holds
//! one plain value, or a plain value. Each plant of the first list stays a site. CPython runs the
//! plants in `tests/test_collector_false_pass_python_module_attribute.py`.

use super::*;

const UTIL: &str = "import cProfile as cp\nvalue = 1\n";

/// The number of `module_value` sites in the last module; `app.util` holds a module that has a
/// hazard name, and the other modules are given as they are.
fn sites_of(consumer: &str, others: &[(&str, &str)]) -> usize {
    let mut all: Vec<(&str, &str)> = vec![("app.util", UTIL)];
    all.extend_from_slice(others);
    all.push(("app.k", consumer));
    let trees: Vec<_> = all
        .iter()
        .map(|(_, text)| crate::test_tree(text, 14).expect("valid probe"))
        .collect();
    let binders: Vec<_> = trees.iter().map(Binders::of).collect();
    let modules: Vec<_> = all
        .iter()
        .zip(trees)
        .map(|((name, text), tree)| {
            let rel = format!("{}.py", name.replace('.', "/"));
            Module::new(rel, (*name).to_owned(), (*text).to_owned(), tree)
        })
        .collect();
    let (_, found) = split(&modules, &binders, (None, false), false);
    let last = modules.len() - 1;
    found
        .into_iter()
        .filter(|(index, site)| *index == last && site.detail == "module_value")
        .count()
}

#[test]
fn a_read_on_a_receiver_that_can_be_a_module_is_a_site() {
    for source in [
        "from app import util\ndef f():\n    return util.cp\n",
        "def f(m):\n    return m.cp\n",
        "def f(g):\n    return g().cp\n",
        // `self` is no proof: `K.go(util)` calls the method with a module.
        "class K:\n    def go(self):\n        return self.cp\n",
        "class K:\n    @property\n    def go(self):\n        return self.cp\n",
        "def f(self):\n    return self.cp\n",
        "def f():\n    x = 'a'\n    x = util\n    return x.cp\n",
        "def f(m):\n    x = m\n    return x.cp\n",
        "def f():\n    x = g()\n    return x.cp\n",
        "class K: ...\nK = util\ndef f():\n    k = K()\n    return k.cp\n",
        // a class that is not proven
        "from lib import Base\nclass K(Base): ...\ndef f():\n    return K().cp\n",
        "import types\nclass K(types.ModuleType): ...\ndef f():\n    return K().cp\n",
        "class K(metaclass=Meta): ...\ndef f():\n    return K().cp\n",
        "class K:\n    def __new__(cls):\n        return util\ndef f():\n    return K().cp\n",
        "def create(cls):\n    return util\nclass K:\n    __new__ = create\ndef f():\n    return K().cp\n",
        "class K:\n    __new__: object = create\ndef f():\n    return K().cp\n",
        "class K: ...\nK.__new__ = create\ndef f():\n    return K().cp\n",
        "class K: ...\nsetattr(K, '__new__', create)\ndef f():\n    return K().cp\n",
        "def dataclass(c):\n    return c\n@dataclass\nclass K: ...\ndef f():\n    return K().cp\n",
        "@wrap\nclass K: ...\ndef f():\n    return K().cp\n",
        "class K: ...\nclass M(K, types.ModuleType): ...\ndef f():\n    return K().cp\n",
        "class K: ...\nclass K: ...\ndef f():\n    return K().cp\n",
        "def h():\n    class M(K, types.ModuleType): ...\nclass K: ...\ndef f():\n    return K().cp\n",
        // the final name alone is no identity of a base
        "import mid\nclass K(mid.ABC): ...\ndef f():\n    return K().cp\n",
        "from mid import ABC\nclass K(ABC): ...\ndef f():\n    return K().cp\n",
        // a builtin base that the module binds again, a subscripted project base
        "Exception = alloc\nclass K(Exception): ...\ndef f():\n    return K().cp\n",
        "class B: ...\nclass K(B[int]): ...\ndef f():\n    return K().cp\n",
        "from app.base import B\nclass K(B[int]): ...\ndef f():\n    return K().cp\n",
        "from app.mid import alloc\nclass K:\n    from app.mid import alloc as __new__\ndef f():\n    return K().cp\n",
        "class K:\n    class __new__: ...\ndef f():\n    return K().cp\n",
        // a decorator that is called, rebound or shadowed, and bodies that can bind `__new__`
        "import dataclasses\n@dataclasses.dataclass(frozen=True)\nclass K: ...\ndef f():\n    return K().cp\n",
        "from typing import final\n@final(wrap)\nclass K: ...\ndef f():\n    return K().cp\n",
        "from dataclasses import dataclass\ndataclass = wrap\n@dataclass\nclass K: ...\ndef f():\n    return K().cp\n",
        "class K:\n    match alloc:\n        case __new__: ...\ndef f():\n    return K().cp\n",
        "class K:\n    if alloc:\n        pass\ndef f():\n    return K().cp\n",
        "class K:\n    for __new__ in alloc: ...\ndef f():\n    return K().cp\n",
        "class K:\n    x = (__new__ := alloc)\ndef f():\n    return K().cp\n",
        "class K:\n    x: int = (__new__ := alloc)\ndef f():\n    return K().cp\n",
        "from abc import ABC\nABC = alloc\nclass K(ABC): ...\ndef f():\n    return K().cp\n",
        "import enum\nenum = alloc\nclass K(enum.Enum): ...\ndef f():\n    return K().cp\n",
        "class K:\n    def m(self, a=(__new__ := alloc)): ...\ndef f():\n    return K().cp\n",
        "class K:\n    def m(self) -> (__new__ := alloc): ...\ndef f():\n    return K().cp\n",
        "class K:\n    class N(__new__ := alloc): ...\ndef f():\n    return K().cp\n",
        "import dataclasses as dc\ndc.dataclass = wrap\n@dc.dataclass\nclass K: ...\ndef f():\n    return K().cp\n",
        "import abc\nabc.ABC = alloc\nclass K(abc.ABC): ...\ndef f():\n    return K().cp\n",
        "class K:\n    x: (__new__ := alloc)\ndef f():\n    return K().cp\n",
        "class K: ...\nfrom app.util import *\ndef f():\n    return K().cp\n",
    ] {
        assert!(sites_of(source, &[]) >= 1, "{source}");
    }
}

#[test]
fn a_read_on_a_receiver_that_is_provably_no_module_is_no_site() {
    for source in [
        "def f():\n    x = 'a'\n    return x.cp\n",
        "def f():\n    x = [1]\n    return x.cp\n",
        "class K: ...\ndef f():\n    k = K()\n    return k.cp\n",
        "class K: ...\ndef f():\n    return K().cp\n",
        "def f():\n    return 'a'.cp\n",
        "class B: ...\nclass K(B): ...\ndef f():\n    return K().cp\n",
        "class K(Exception): ...\ndef f():\n    return K().cp\n",
        "import enum\nclass K(enum.Enum): ...\ndef f():\n    return K().cp\n",
        "from enum import Enum\nclass K(Enum): ...\ndef f():\n    return K().cp\n",
        "from typing import Generic\nclass K(Generic[T]): ...\ndef f():\n    return K().cp\n",
        "from dataclasses import dataclass\n@dataclass\nclass K: ...\ndef f():\n    return K().cp\n",
        "import dataclasses\n@dataclasses.dataclass\nclass K: ...\ndef f():\n    return K().cp\n",
    ] {
        assert_eq!(sites_of(source, &[]), 0, "{source}");
    }
}

#[test]
fn a_class_of_another_module_is_proven_through_its_import() {
    let base = ("app.base", "class B:\n    pass\n");
    let proven = "from app.base import B\nclass K(B): ...\ndef f():\n    return K().cp\n";
    assert_eq!(sites_of(proven, &[base]), 0);
    let bad = (
        "app.base",
        "import types\nclass B(types.ModuleType):\n    pass\n",
    );
    assert_eq!(sites_of(proven, &[bad]), 1);
    let other = (
        "app.m",
        "from app.base import B\nimport types\nclass M(B, types.ModuleType): ...\n",
    );
    assert_eq!(sites_of(proven, &[base, other]), 1);
    let qualified = "import app.base\nclass K(app.base.B): ...\ndef f():\n    return K().cp\n";
    assert_eq!(sites_of(qualified, &[base]), 0);
    assert_eq!(sites_of(qualified, &[bad]), 1);
    // A project class named like a library base is the project class.
    let own = (
        "app.mid",
        "class ABC:\n    def __new__(cls):\n        return util\n",
    );
    let through = "from app import mid\nclass K(mid.ABC): ...\ndef f():\n    return K().cp\n";
    assert_eq!(sites_of(through, &[own]), 1);
    // A decorator named `dataclass` is trusted through its import, not by its name.
    let wrap = ("app.mid", "def dataclass(c):\n    return c\n");
    let own =
        "from app.mid import dataclass\n@dataclass\nclass K: ...\ndef f():\n    return K().cp\n";
    assert_eq!(sites_of(own, &[wrap]), 1);
    // The defining module binds the class name again: the import gets the new value.
    let rebound = ("app.base", "class K:\n    pass\nK = alloc\n");
    let consumer = "from app.base import K\ndef f():\n    return K().cp\n";
    assert_eq!(sites_of(consumer, &[rebound]), 1);
    let plain = ("app.base", "class K:\n    pass\n");
    assert_eq!(sites_of(consumer, &[plain]), 0);
    // The class is replaced through an alias of its module or by a string name.
    for write in [
        "mid.K = alloc",
        "setattr(mid, 'K', alloc)",
        "vars(mid)['K'] = alloc",
    ] {
        let writer = format!("import app.base as mid\n{write}\n");
        let other = ("app.w", writer.as_str());
        assert_eq!(sites_of(consumer, &[plain, other]), 1, "{write}");
    }
    // A source root that holds `dataclasses` shadows the library decorator.
    let shadow = ("dataclasses", "def dataclass(c):\n    return c\n");
    let decorated = "from dataclasses import dataclass\n@dataclass\nclass K: ...\ndef f():\n    return K().cp\n";
    assert_eq!(sites_of(decorated, &[shadow]), 1);
    assert_eq!(sites_of(decorated, &[]), 0);
    // An alias of a rebound import carries no identity.
    let mid = ("app.mid", "class K:\n    pass\n");
    let alias = "from app.mid import K\nK = alloc\nAlias = K\ndef f():\n    return Alias().cp\n";
    assert_eq!(sites_of(alias, &[mid]), 1);
}
