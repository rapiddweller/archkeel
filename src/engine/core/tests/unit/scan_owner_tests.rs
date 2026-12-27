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
        (
            "from app.lib.base import Base\nclass Page(Base):\n    def read(self): pass",
            "UNKNOWN",
        ),
        (
            "class Base: pass\nclass Mid(Base): pass\nclass Page(Mid):\n    def read(self): pass",
            "PASS",
        ),
        (
            "from abc import ABCMeta as Meta\nclass Base(metaclass=Meta): pass\nclass Page(Base):\n    def read(self): pass",
            "PASS",
        ),
        (
            "from abc import ABCMeta\nclass Page(metaclass=ABCMeta):\n    def read(self): pass",
            "PASS",
        ),
        (
            "from dataclasses import dataclass\n@dataclass\nclass Page:\n    def read(self): pass",
            "PASS",
        ),
        (
            "class Page:\n    def read(self): pass\n    locals().pop('read')",
            "UNKNOWN",
        ),
        (
            "class Page:\n    def read(self): pass\n    del vars()['read']",
            "UNKNOWN",
        ),
        (
            "class Page:\n    def read(self): pass\n    seen = locals().get('read')",
            "PASS",
        ),
        (
            "class Page:\n    def read(self): pass\ndef make(): return Page()\np = make()",
            "PASS",
        ),
        ("class Page:\n    def read(self): pass", "PASS"),
        (
            "class Page:\n    def read(self): pass\ndef make(): return Page()",
            "PASS",
        ),
        (
            "class Page:\n    def read(self): pass\ndef make():\n    p = Page()\n    return p",
            "PASS",
        ),
        ("class Page: pass", "FAIL"),
        (
            "from __future__ import annotations\nclass Page:\n    def read(self): pass\nclass Other: pass\ndef f(x: Page | Other): pass",
            "PASS",
        ),
        (
            "class Page:\n    def __getitem__(self, k): pass\n    def read(self): pass",
            "PASS",
        ),
        (
            "class Base: pass\nclass Page(Base):\n    def read(self): pass",
            "PASS",
        ),
        (
            "class Meta(type):\n    def __new__(m, n, b, ns):\n        ns.pop('read', None)\n        return super().__new__(m,n,b,ns)\nclass Base(metaclass=Meta): pass\nclass Page(Base):\n    def read(self): pass",
            "UNKNOWN",
        ),
        (
            "class Page:\n    def read(self): pass\ndel Page.read",
            "UNKNOWN",
        ),
        (
            "def replace(cls): return type('Empty', (), {})\n@replace\nclass Page:\n    def read(self): pass",
            "UNKNOWN",
        ),
    ] {
        fs::write(root.join("src/app/lib/impl.py"), code).unwrap();
        check_rule(&frame(&request(&root)).0, "S8-CONFORMITY", expected);
    }
}

#[test]
fn a_written_method_replacement_holds_conformity() {
    let mut lib = node("lib");
    lib["types"] = json!([{"kind":"opaque","name":"Page","binding":"app.lib.impl:Page","methods":[{"name":"read"}]}]);
    let root = member_repo("written-method-replacement", lib, "3.11");
    let provider = "class Page:\n    def read(self): pass\ndef other(self): pass\n";
    let impl_path = root.join("src/app/lib/impl.py");
    let client_path = root.join("src/app/cli/__init__.py");
    for (statement, expected) in [
        ("Page.read = other", "UNKNOWN"),
        ("Page.read += other", "UNKNOWN"),
        ("del Page.read", "UNKNOWN"),
        ("seen = Page.read", "PASS"),
    ] {
        for change in [
            format!("{statement}\n"),
            format!("def change():\n    {statement}\n"),
        ] {
            fs::write(&impl_path, format!("{provider}{change}")).unwrap();
            fs::write(&client_path, "").unwrap();
            check_rule(&frame(&request(&root)).0, "S8-CONFORMITY", expected);
            fs::write(&impl_path, provider).unwrap();
            fs::write(
                &client_path,
                format!("from app.lib.impl import Page, other\n{change}"),
            )
            .unwrap();
            check_rule(&frame(&request(&root)).0, "S8-CONFORMITY", expected);
        }
    }
}
