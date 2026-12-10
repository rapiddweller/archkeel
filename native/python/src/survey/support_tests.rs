// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the construct capabilities of the reply (AD-737). A `forbidden_construct` rule passes
// on an absence only when its construct is `supported`; each form that can hide a site must make
// the construct `partial`, also when one module of many has it.

use std::collections::BTreeSet;

use archkeel_facts::ConstructFact;

use super::{Construct, Seen, Support};
use crate::survey::targets::tests::surveyed;

/// The constructs whose support depends on the code: the run states them `supported` and each
/// module with a hiding form carries a gap (#1537).
const PER_MODULE: [Construct; 13] = [
    Construct::BroadExcept,
    Construct::DunderDict,
    Construct::Vars,
    Construct::StringLiteralCompare,
    Construct::Getattr,
    Construct::Hasattr,
    Construct::Setattr,
    Construct::Delattr,
    Construct::Eval,
    Construct::Exec,
    Construct::Cast,
    Construct::DynamicImport,
    Construct::TypeIgnore,
];

#[test]
fn downgrade_and_meet_keep_the_worse_support_of_each_construct() {
    let start = Support::start();
    assert_eq!(start.of(Construct::Assert), Seen::Supported);
    assert_eq!(start.of(Construct::AnyAnnotation), Seen::Supported);
    for construct in PER_MODULE {
        assert_eq!(start.of(construct), Seen::Supported, "{construct:?}");
        let mut one = Support::start();
        one.downgrade(construct);
        assert_eq!(one.of(construct), Seen::Partial);
        // The meet is the worse of both, in either order.
        let mut left = Support::start();
        left.meet(&one);
        let mut right = one.clone();
        right.meet(&Support::start());
        assert_eq!(left, right);
        assert_eq!(left.of(construct), Seen::Partial);
        let others = Construct::PER_MODULE
            .iter()
            .filter(|c| **c != construct && **c != Construct::Assert);
        assert!(others.into_iter().all(|c| left.of(*c) == Seen::Supported));
    }
}

#[test]
fn the_run_states_each_construct_of_a_module_supported() {
    let mut one = Support::start();
    one.downgrade(Construct::Cast);
    one.downgrade(Construct::StringLiteralCompare);
    let mut run = Support::start();
    run.meet(&one);
    run.settle();
    assert_eq!(run.of(Construct::Cast), Seen::Supported);
    assert_eq!(run.of(Construct::StringLiteralCompare), Seen::Supported);
}

#[test]
fn the_reply_lists_each_construct_once_in_its_order() {
    let words: Vec<&str> = Support::start().reply().iter().map(|(w, _)| *w).collect();
    assert_eq!(
        words,
        [
            "assert",
            "broad_except",
            "dunder_dict",
            "vars",
            "string_literal_compare",
            "getattr",
            "any_annotation",
            "dynamic_import",
            "cast",
            "type_ignore",
            "placeholder_body",
            "hasattr",
            "setattr",
            "delattr",
            "eval",
            "exec"
        ]
    );
}

#[test]
fn an_unread_placeholder_retains_partial_coverage() {
    let mut unread = Support::start();
    unread.observe_placeholder(super::PlaceholderCoverage::Incomplete);
    unread.meet(&Support::start());
    assert!(unread.reply().contains(&("placeholder_body", "partial")));
}

/// The survey of a project with a clean module and one module with this source.
fn survey(source: &str) -> crate::survey::Survey {
    surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/clean.py", "value = 1\n"),
        ("src/app/page.py", source),
    ])
}

/// The constructs that an `unseen_form` record says can hide in `app.page`; no other module has one.
fn hidden(source: &str) -> BTreeSet<&'static str> {
    let found = survey(source);
    let mut words = BTreeSet::new();
    for record in &found.constructs {
        let ConstructFact::UnseenForm(data) = &record.data else {
            continue;
        };
        assert!(
            data.owner.split(':').next() == Some("app.page"),
            "only the module with the form has a record: {}",
            data.owner
        );
        let known = Construct::ALL
            .iter()
            .find(|c| c.word() == data.construct)
            .unwrap();
        words.insert(known.word());
    }
    words
}

type Forms = Vec<(Construct, &'static [&'static str])>;

/// The forms that can hide a builtin call, a dunder dict or an exception handler.
fn builtin_forms() -> Forms {
    vec![
        (
            Construct::BroadExcept,
            &[
                "try:\n    pass\nexcept ValueError:\n    pass\n",
                "E = Exception\ntry:\n    pass\nexcept E:\n    pass\n",
            ],
        ),
        (
            Construct::Vars,
            &[
                "f = vars\n",
                "vars = other\nvalue = vars(item)\n",
                "o = M.vars\n",
            ],
        ),
        (
            Construct::Getattr,
            &[
                "f = getattr\n",
                "getattr = other\nvalue = getattr(item, 'name')\n",
                "value = builtins.getattr(item, 'name')\n",
            ],
        ),
        (
            Construct::Hasattr,
            &[
                "f = hasattr\n",
                "hasattr = other\nvalue = hasattr(item, 'name')\n",
            ],
        ),
        (Construct::Setattr, &["f = setattr\n"]),
        (Construct::Delattr, &["f = delattr\n", "x = o.delattr\n"]),
        (Construct::Eval, &["f = eval\n"]),
        (Construct::Exec, &["f = exec\n", "o.exec(x)\n"]),
    ]
}

/// The forms that can hide a cast, a loader or a type ignore.
fn module_forms() -> Forms {
    vec![
        (
            Construct::Cast,
            &[
                "from typing import cast as c\nf = c\n",
                "import typing\nf = typing.cast\n",
                "import typing\nf = typing\n",
                "from typing import *\n",
                "value = mod.cast(int, item)\n",
                "import typing\nvalue = typing.__dict__['cast'](int, 1)\n",
                "import typing\nvalue = typing.__getattribute__('cast')(int, 1)\n",
                "import typing\nvalue = getattr(typing, 'cast')\n",
                "cast = other\nvalue = cast(int, item)\n",
            ],
        ),
        (
            Construct::TypeIgnore,
            &[
                "# type: ignore[attr-defined]\n",
                "import os  # type: ignore\n",
                "def f(a):  # type: ignore[arg-type]\n    return a\n",
            ],
        ),
        (
            Construct::DynamicImport,
            &[
                "import importlib\nf = importlib.import_module\n",
                "from importlib import import_module as m\nf = m\n",
                "f = __import__\n",
                "import importlib\nf = importlib\n",
                "from importlib import *\n",
                "value = mod.import_module('x')\n",
            ],
        ),
    ]
}

// Each form below can hide a site of its construct (the CLI plants in
// `tests/test_cli_python_profile_limits.py` run each one through Python and the rule stays
// UNKNOWN). The module that has it must carry an `unseen_form` record for the construct.
#[test]
fn each_form_that_can_hide_a_construct_is_a_record_of_its_module() {
    let cases: Forms = builtin_forms().into_iter().chain(module_forms()).collect();
    for (construct, sources) in cases {
        for source in sources {
            assert!(
                hidden(source).contains(construct.word()),
                "{construct:?}: {source}: {:?}",
                hidden(source)
            );
        }
    }
    let compare = survey("clean = helper()\nvalue = item in ('ready', 'done')\n");
    let gap = compare
        .constructs
        .iter()
        .find(|row| {
            matches!(&row.data, ConstructFact::UnseenForm(data)
            if data.construct == Construct::StringLiteralCompare.word())
        })
        .expect("unread comparison");
    assert!(compare
        .evidence
        .iter()
        .any(|evidence| { gap.evidence_ids.contains(&evidence.id) && evidence.line == 2 }));
}

#[test]
fn a_comparison_does_not_read_an_assigned_value_as_its_written_operand() {
    let read = survey("expected = 'ready'\nmatch_name = name == expected\n");
    assert!(
        hidden("expected = 'ready'\nmatch_name = name == expected\n")
            .contains(Construct::StringLiteralCompare.word())
    );
    assert!(!read
        .constructs
        .iter()
        .any(|row| matches!(row.data, ConstructFact::StringLiteralCompare(_))));
    let written = survey("match_name = name == 'ready'\n");
    assert!(written
        .constructs
        .iter()
        .any(|row| matches!(row.data, ConstructFact::StringLiteralCompare(_))));
}

#[test]
fn a_site_that_a_record_states_is_no_hidden_form_and_a_clean_module_has_no_gap() {
    for source in [
        "value = 1\n",
        "value = getattr(item, 'name')\n",
        "value = hasattr(item, 'name')\n",
        "setattr(item, 'name', 1)\ndelattr(item, 'name')\n",
        "value = vars(item)\n",
        "value = item.__dict__\n",
        "from typing import cast\nvalue = cast(int, item)\n",
        "import typing\nvalue = typing.cast(int, item)\nx: typing.Any = 1\n",
        "import importlib\nvalue = importlib.import_module('x')\n",
        "value = __import__('x')\n",
        "# The type of the value is a note.\nvalue = 1\n",
        // A name in a table of names is data: no lookup reads it here.
        "BANNED = {'__builtins__', 'eval', 'builtins'}\n",
        "GLOBALS = {'__builtins__': {}}\n",
        "import sys\nsys.modules['x'] = 1\n",
        "def refused(node):\n    return node.value == '__builtins__'\n",
        "key = '__dict__'\n",
        "import ast\nvalue = ast.parse('x', mode='eval')\n",
    ] {
        let found = hidden(source);
        // `value = getattr(...)` and the like have no hiding form of their own.
        assert!(
            found.is_empty() || found == BTreeSet::from(["dunder_dict"]),
            "{source}: {found:?}"
        );
    }
}

#[test]
fn runtime_text_does_not_hide_written_constructs() {
    for source in ["value = eval(text)\n", "exec(text)\n", "g = compile\n"] {
        let found = hidden(source);
        assert!(found.is_empty(), "{source}: {found:?}");
    }
}

#[test]
fn a_plain_attribute_of_typing_is_no_hidden_use_and_a_dunder_attribute_is() {
    assert!(hidden("import typing\nx: typing.Any = 1\nv = typing.cast(int, 1)\n").is_empty());
    assert!(hidden("import typing\nv = typing.__dict__\n").contains("cast"));
}

/// The constructs that an `unseen_form` record names for `module`, in a survey of `files`.
fn hidden_in(files: &[(&str, &str)], module: &str) -> BTreeSet<&'static str> {
    let found = surveyed(files);
    let mut words = BTreeSet::new();
    for record in &found.constructs {
        let ConstructFact::UnseenForm(data) = &record.data else {
            continue;
        };
        if data.owner == module {
            let known = Construct::ALL
                .iter()
                .find(|c| c.word() == data.construct)
                .unwrap();
            words.insert(known.word());
        }
    }
    words
}

#[test]
fn a_callable_that_a_module_hands_to_its_importers_hides_its_site_there() {
    let init = ("src/app/__init__.py", "");
    let page = "from app.helper import c\nvalue = c(int, 1)\n";
    // The helper holds only the import: its importer calls `typing.cast` under the alias.
    let files = [
        init,
        ("src/app/helper.py", "from typing import cast as c\n"),
        ("src/app/page.py", page),
    ];
    assert!(hidden_in(&files, "app.page").contains("cast"));
    assert!(hidden_in(&files, "app.helper").is_empty());
    // The chain goes on: the importer binds the name again, so its own importer calls it too.
    let chain = [
        init,
        ("src/app/helper.py", "from typing import cast as c\n"),
        ("src/app/page.py", page),
        (
            "src/app/top.py",
            "from app.page import c\nvalue = c(int, 2)\n",
        ),
    ];
    assert!(hidden_in(&chain, "app.top").contains("cast"));
    // A helper that hands on a loader, and one that hides a builtin by its name.
    let loader = [
        init,
        (
            "src/app/helper.py",
            "from importlib import import_module as m\n",
        ),
        (
            "src/app/page.py",
            "from app.helper import m\nvalue = m('x')\n",
        ),
    ];
    assert!(hidden_in(&loader, "app.page").contains("dynamic_import"));
    let builtin = [
        init,
        ("src/app/helper.py", "get = getattr\n"),
        (
            "src/app/page.py",
            "from app.helper import get\nvalue = get(1, 'a')\n",
        ),
    ];
    assert!(hidden_in(&builtin, "app.page").contains("getattr"));
    // A module that imports nothing from a helper of aliases has no record.
    // A value that the importer computed is no callable: an integer reaches no cast.
    let value = [
        init,
        ("src/app/helper.py", "from typing import cast as c\n"),
        ("src/app/page.py", page),
        ("src/app/top.py", "from app.page import value\n"),
    ];
    assert!(hidden_in(&value, "app.top").is_empty());
    let alone = [
        init,
        ("src/app/helper.py", "from typing import cast as c\n"),
        ("src/app/page.py", "value = 1\n"),
    ];
    assert!(hidden_in(&alone, "app.page").is_empty());
}

#[test]
fn chained_and_destructured_aliases_expose_construct_callables_to_importers() {
    let init = ("src/app/__init__.py", "");
    for (helper, importer, expected) in [
        (
            "unused = hidden = hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused = hidden = hasattr\n",
            "from app.helper import unused\nvalue = unused(item, 'x')\n",
            "hasattr",
        ),
        (
            "a = b = getattr\nc = d = a\n",
            "from app.helper import d\nvalue = d(item, 'x')\n",
            "getattr",
        ),
        (
            "obj.attr = hidden = hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused, hidden = 1, hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "[first, *rest, last] = [getattr, 1, 2, hasattr]\n",
            "from app.helper import last\nvalue = last(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused = (hidden, other) = (hasattr, 1)\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "from builtins import hasattr as h\nunused = hidden = h\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "import builtins as b\nunused = hidden = b.hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
        (
            "unused = (hidden := hasattr)\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
            "hasattr",
        ),
    ] {
        let files = [
            init,
            ("src/app/helper.py", helper),
            ("src/app/page.py", importer),
        ];
        assert!(
            hidden_in(&files, "app.page").contains(expected),
            "helper={helper:?} importer={importer:?} got={:?}",
            hidden_in(&files, "app.page")
        );
    }
}

#[test]
fn unrelated_or_shadowed_chained_assignments_do_not_expose_constructs() {
    let init = ("src/app/__init__.py", "");
    for (helper, importer) in [
        (
            "def clean(obj, name):\n    return False\nunused = hidden = clean\n",
            "from app.helper import hidden, unused\nvalue = hidden(item, 'x')\n",
        ),
        (
            "a = b = 'hasattr'\nc = d = 1\n",
            "from app.helper import b, d\n",
        ),
        (
            "def hasattr(obj, name):\n    return False\nunused = hidden = hasattr\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
        ),
        (
            "def make():\n    unused = hidden = hasattr\n    return hidden\n",
            "from app.helper import make\n",
        ),
    ] {
        let files = [
            init,
            ("src/app/helper.py", helper),
            ("src/app/page.py", importer),
        ];
        assert!(
            hidden_in(&files, "app.page").is_empty(),
            "helper={helper:?} importer={importer:?} got={:?}",
            hidden_in(&files, "app.page")
        );
    }
}
