// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The form of the branch `__getattr__` (#2232): exactly the branches and one final raise.

use ruff_python_ast::Stmt;

use super::branches;

fn found(source: &str) -> Option<Vec<(String, u32, String, String)>> {
    let tree = crate::test_tree(source, 12).expect("the probe parses");
    let Some(Stmt::FunctionDef(function)) = tree.body.first() else {
        return None;
    };
    let free = |name: &str| name == "AttributeError";
    branches(function, &free).map(|list| {
        list.into_iter()
            .map(|item| (item.key, item.level, item.module, item.name))
            .collect()
    })
}

const RAISE: &str = "    raise AttributeError(f\"no {name!r} in {__name__!r}\")\n";

fn function(body: &str) -> String {
    format!("def __getattr__(name):\n{body}{RAISE}")
}

#[test]
fn a_function_of_branches_and_one_raise_is_read() {
    let two = function(
        "    if name == 'a':\n        from ._a import a\n        return a\n\
         \n    if name == 'b':\n        from pkg.b import thing as b\n        return b\n",
    );
    let keys = found(&two).expect("two branches");
    assert_eq!(
        keys,
        [
            ("a".into(), 1, "_a".into(), "a".into()),
            ("b".into(), 0, "pkg.b".into(), "thing".into()),
        ]
    );
}

#[test]
fn each_other_form_is_not_read() {
    let branch = "    if name == 'a':\n        from ._a import a\n        return a\n";
    let cases = [
        // No branch, or no final raise.
        function(""),
        format!("def __getattr__(name):\n{branch}"),
        // A statement that can run code beside the branches.
        function(&format!("    print(name)\n{branch}")),
        function(&format!("{branch}    other()\n")),
        // A branch with another body, test or return.
        function("    if name == 'a':\n        from ._a import a\n        return a or None\n"),
        function("    if name == 'a':\n        from ._a import a\n        a.x = 1\n        return a\n"),
        function("    if name.lower() == 'a':\n        from ._a import a\n        return a\n"),
        function("    if name in ('a',):\n        from ._a import a\n        return a\n"),
        function("    if name == 'a':\n        from ._a import a\n        return other\n"),
        function("    if name == 'a':\n        from ._a import a\n        return a\n    else:\n        pass\n"),
        // A star import, a package import (it can bind a submodule), two names, a repeated key.
        function("    if name == 'a':\n        from ._a import *\n        return a\n"),
        function("    if name == 'a':\n        from . import a\n        return a\n"),
        function("    if name == 'a':\n        from ._a import a, b\n        return a\n"),
        function(&format!("{branch}{branch}")),
        // The raise: another class, a call argument that runs code, a cause.
        format!("def __getattr__(name):\n{branch}    raise ValueError(name)\n"),
        format!("def __getattr__(name):\n{branch}    raise AttributeError(make(name))\n"),
        format!("def __getattr__(name):\n{branch}    raise AttributeError(name) from err\n"),
        // Parameters.
        format!("def __getattr__(name, other):\n{branch}{RAISE}"),
        format!("def __getattr__(*name):\n{branch}{RAISE}"),
        format!("def __getattr__(name='a'):\n{branch}{RAISE}"),
    ];
    for source in cases {
        assert_eq!(found(&source), None, "{source}");
    }
}
