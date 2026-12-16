// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the owner evidence for unsigned methods in a native Python scan.

use super::*;

#[test]
fn unsigned_method_requires_a_stable_owner() {
    let mut lib = node("lib");
    lib["types"] = json!([{"kind":"opaque","name":"Page","binding":"app.lib.impl:Page","methods":[{"name":"read"}]}]);
    let root = member_repo("owner", lib, "3.11");
    fs::write(
        root.join("src/app/lib/base.py"),
        "class Meta(type): pass\nclass Root(metaclass=Meta): pass\nclass Base(Root): pass\n",
    )
    .unwrap();
    for (code, expected) in [
        ("from app.lib.base import Base\nclass Page(Base):\n    def read(self): pass", "UNKNOWN"),
        ("class Base: pass\nexpose(Base)\nclass Mid(Base): pass\nclass Page(Mid):\n    def read(self): pass", "UNKNOWN"),
        ("class Base: pass\nclass Mid(Base): pass\nclass Page(Mid):\n    def read(self): pass", "PASS"),
        ("from abc import ABCMeta as Meta\nclass Base(metaclass=Meta): pass\nclass Page(Base):\n    def read(self): pass", "PASS"),
        ("from abc import ABCMeta\nclass Page(metaclass=ABCMeta):\n    def read(self): pass", "PASS"),
        ("import abc\nabc.ABCMeta = type\nclass Page(metaclass=abc.ABCMeta):\n    def read(self): pass", "UNKNOWN"),
        ("from dataclasses import dataclass\n@dataclass\nclass Page:\n    def read(self): pass", "PASS"),
        ("import dataclasses\ndataclasses.dataclass = lambda cls: object\nfrom dataclasses import dataclass\n@dataclass\nclass Page:\n    def read(self): pass", "UNKNOWN"),
        ("class Page:\n    def read(self): pass\n    locals().pop('read')", "UNKNOWN"),
        ("class Page:\n    def read(self): pass\n    del vars()['read']", "UNKNOWN"),
        ("class Page:\n    def read(self): pass\n    seen = locals().get('read')", "PASS"),
        ("from unittest.mock import patch\nclass Page: pass\ndef make(): return Page()\np = make()\npatch.object(p.__class__, 'read', lambda self: None, create=True).start()", "UNKNOWN"),
        ("class Page:\n    def read(self): pass\ndef make(): return Page()\np = make()", "PASS"),
        ("class Page:\n    def read(self): pass", "PASS"),
        ("class Page:\n    def read(self): pass\ndef make(): return Page()", "PASS"),
        ("class Page:\n    def read(self): pass\ndef make():\n    p = Page()\n    return p", "PASS"),
        ("class Page:\n    def read(self): pass\ndef make(): return Page", "UNKNOWN"),
        ("from unittest.mock import patch\nclass Page: pass\nregistry = {'page': Page}\np = patch.object(registry['page'], 'read', lambda self: None, create=True)\np.start()", "UNKNOWN"),
        ("class Page: pass", "FAIL"),
        ("import builtins as b\nalias = b\nclass Page:\n    def read(self): pass\nalias.exec('del Page.read')", "UNKNOWN"),
        ("from builtins import exec as run\nclass Page:\n    def read(self): pass\nrun('del Page.read')", "UNKNOWN"),
        ("from __future__ import annotations\nclass Page:\n    def read(self): pass\nclass Other: pass\ndef f(x: Page | Other): pass", "PASS"),
        ("class Page:\n    def __getitem__(self, k): pass\n    def read(self): pass", "PASS"),
        ("class Base: pass\nclass Page(Base):\n    def read(self): pass", "PASS"),
        ("class Meta(type):\n    def __new__(m, n, b, ns):\n        ns.pop('read', None)\n        return super().__new__(m,n,b,ns)\nclass Base(metaclass=Meta): pass\nclass Page(Base):\n    def read(self): pass", "UNKNOWN"),
        ("class Page:\n    def read(self): pass\nexec('del Page.read')", "UNKNOWN"),
        ("from unittest.mock import patch\nclass Page: pass\np = patch.object(Page, 'read', lambda self: None, create=True)\np.start()", "UNKNOWN"),
        ("from builtins import setattr as put\nclass Page: pass\nput(Page, 'read', lambda self: None)", "UNKNOWN"),
        ("class Page:\n    def read(self): pass\ndel Page.read", "UNKNOWN"),
        ("class Page:\n    def read(self): pass\nglobals()['Page'] = type('Empty', (), {})", "UNKNOWN"),
        ("def replace(cls): return type('Empty', (), {})\n@replace\nclass Page:\n    def read(self): pass", "UNKNOWN"),
    ] {
        fs::write(root.join("src/app/lib/impl.py"), code).unwrap();
        check_rule(&frame(&request(&root)).0, "S8-CONFORMITY", expected);
    }
}
