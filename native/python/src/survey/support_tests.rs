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
/// module with a hiding form carries a gap (#1537), except `string_literal_compare`.
const PER_MODULE: [Construct; 13] = [
    Construct::AnyAnnotation,
    Construct::BroadExcept,
    Construct::DunderDict,
    Construct::Vars,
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
    for construct in PER_MODULE
        .into_iter()
        .chain([Construct::StringLiteralCompare])
    {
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
    // `string_literal_compare` stays run-wide: it needs the type of an operand.
    assert_eq!(run.of(Construct::StringLiteralCompare), Seen::Partial);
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
fn a_protocol_receipt_does_not_claim_unconditional_support_on_the_wire() {
    let mut conditional = Support::start();
    conditional.observe_placeholder(super::PlaceholderCoverage::UsesProtocol);
    assert!(conditional.placeholder_under_premise());
    assert!(conditional
        .reply()
        .contains(&("placeholder_body", "partial")));
    let mut unread = Support::start();
    unread.downgrade(Construct::Placeholder);
    conditional.meet(&unread);
    assert!(!conditional.placeholder_under_premise());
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
        // `any_annotation` has its own tests: an annotation that no rule proves hides it.
        if *known != Construct::AnyAnnotation {
            words.insert(known.word());
        }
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
            Construct::DunderDict,
            &[
                "value = getattr(item, '__dict__')\n",
                "value = table['__dict__']\n",
                "value = item.__getattribute__('__dict__')\n",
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
                "value = globals()['getattr'](item, 'name')\n",
            ],
        ),
        (
            Construct::Hasattr,
            &[
                "f = hasattr\n",
                "hasattr = other\nvalue = hasattr(item, 'name')\n",
                "import builtins\n",
                "value = eval('hasattr(item, 1)')\n",
                "name = fn.__globals__\n",
                "value = ns['__builtins__']\n",
                "value = find_class('builtins', 'hasattr')\n",
                "import builtins as b\n",
            ],
        ),
        (
            Construct::Setattr,
            &[
                "f = setattr\n",
                "value = vars(__builtins__)['setattr']\n",
                "value = getattr(mod, 'setattr')\n",
            ],
        ),
        (
            Construct::Delattr,
            &[
                "f = delattr\n",
                "x = o.delattr\n",
                "from builtins import delattr\n",
            ],
        ),
        (
            Construct::Eval,
            &["f = eval\n", "exec('value = eval(x)')\n", "g = compile\n"],
        ),
        (
            Construct::Exec,
            &["f = exec\n", "value = eval('exec(x)')\n", "o.exec(x)\n"],
        ),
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
                "def f():\n    from typing import cast as k\n    return k(int, 1)\n",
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
    let compare = survey("value = item in ('ready', 'done')\n");
    assert_eq!(
        compare.support.of(Construct::StringLiteralCompare),
        Seen::Partial
    );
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
        "def refused(node):\n    return node.value == '__builtins__' or node.id in {'eval'}\n",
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
fn a_text_that_runs_hides_each_construct_that_it_can_hold() {
    // A declared reach of the `eval` site bounds what the text loads, not what it builds.
    for source in ["value = eval(text)\n", "exec(text)\n", "g = compile\n"] {
        let found = hidden(source);
        for construct in Construct::PER_MODULE {
            if !matches!(construct, Construct::TypeIgnore | Construct::AnyAnnotation) {
                assert!(
                    found.contains(construct.word()),
                    "{construct:?}: {source}: {found:?}"
                );
            }
        }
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

/// The modules that the `any_annotation` records of a survey of `files` name.
fn any_hidden_in(files: &[(&str, &str)]) -> BTreeSet<String> {
    let found = surveyed(files);
    let mut modules = BTreeSet::new();
    for record in &found.constructs {
        if let ConstructFact::UnseenForm(data) = &record.data {
            if data.construct == "any_annotation" {
                modules.insert(data.owner.clone());
            }
        }
    }
    modules
}

#[test]
fn any_annotation_is_decided_for_each_module_and_a_clean_module_is_proven() {
    let init = ("src/app/__init__.py", "");
    let files = |page: &'static str| {
        vec![
            init,
            (
                "src/app/clean.py",
                "def f(a: int, b: list[str]) -> None:\n    return None\n",
            ),
            ("src/app/page.py", page),
        ]
    };
    // A module whose annotations hold a subscript of a package class is not proven: that class can
    // define `__class_getitem__`. Its neighbour is judged alone.
    let found = any_hidden_in(&files("from other import Thing\nx: Thing[int] = None\n"));
    assert_eq!(found, BTreeSet::from(["app.page".to_owned()]));
    for proven in [
        "x: int = 1\n",
        "from other import Thing\nx: Thing = None\n",
        "import os.path\nfrom pathlib import Path\nx: Path | None = None\n",
        "from typing import Optional\nx: Optional[list[str]] = None\n",
        "from typing import Literal\nx: Literal['a', 'b'] = 'a'\n",
        "class Local: ...\nx: 'Local | None' = None\n",
        "from typing import TypeVar\nT = TypeVar('T')\ndef f(a: T) -> T:\n    return a\n",
    ] {
        assert!(any_hidden_in(&files(proven)).is_empty(), "{proven}");
    }
    // The run states `any_annotation` supported: a module holds it, not the run.
    assert_eq!(
        surveyed(&files("from other import Thing\nx: Thing[int] = None\n"))
            .support
            .of(Construct::AnyAnnotation),
        Seen::Supported
    );
}

#[test]
fn a_name_that_leads_to_any_or_that_the_proof_cannot_read_is_unproven() {
    let init = ("src/app/__init__.py", "");
    let helper = (
        "src/app/helper.py",
        "from typing import Any as Alias\nBox = Alias\n",
    );
    for page in [
        "from app.helper import Alias\nx: Alias = None\n",
        "from app.helper import Box\nx: Box = None\n",
        "Box = int\nBox = str\nx: Box = None\n",
        "def make(): ...\nx: make() = None\n",
        "x: 'not a ( type' = None\n",
        "from typing import *\nx: Foo = None\n",
    ] {
        let found = any_hidden_in(&[init, helper, ("src/app/page.py", page)]);
        assert!(found.contains("app.page"), "{page}: {found:?}");
    }
}

#[test]
fn an_aliased_any_is_a_found_use_and_a_module_with_a_star_import_is_unproven() {
    let init = ("src/app/__init__.py", "");
    for source in [
        "from typing import Any as A\nx: A = None\n",
        "from typing import Any\nx: Any = None\n",
    ] {
        let found = surveyed(&[init, ("src/app/page.py", source)]);
        let signals = found
            .signals
            .iter()
            .filter(|record| record.kind().construct() == Some("any_annotation"));
        assert_eq!(signals.count(), 1, "{source}");
    }
    // A second binder of the alias is no proof: the name can be another object.
    let found = surveyed(&[
        init,
        (
            "src/app/page.py",
            "from typing import Any as A\nA = int\nx: A = None\n",
        ),
    ]);
    assert_eq!(
        found
            .signals
            .iter()
            .filter(|record| record.kind().construct() == Some("any_annotation"))
            .count(),
        0
    );
    assert!(any_hidden_in(&[
        init,
        ("src/app/page.py", "from os.path import *\nx: Foo = 1\n")
    ])
    .contains("app.page"));
}

/// How many annotations of a survey of `files` are recorded as an `Any`, and the modules that the
/// `any_annotation` records hide.
fn any_uses(files: &[(&str, &str)]) -> (usize, BTreeSet<String>) {
    let found = surveyed(files);
    let uses = found
        .signals
        .iter()
        .filter(|record| record.kind().construct() == Some("any_annotation"))
        .count();
    (uses, any_hidden_in(files))
}

#[test]
fn an_any_alias_through_the_project_is_a_found_use_and_an_unfollowable_chain_is_unproven() {
    let init = ("src/app/__init__.py", "");
    let types = |text: &'static str| ("src/app/types.py", text);
    let page = |text: &'static str| ("src/app/page.py", text);
    let found_uses = [
        (
            "from typing import Any\nJSON = Any\n",
            "from app.types import JSON\nx: JSON = 1\n",
        ),
        (
            "from typing import Any, TypeAlias\nJSON: TypeAlias = Any\n",
            "from app.types import JSON\ndef f(x: JSON) -> None: ...\n",
        ),
        (
            "from typing import Any\ntype JSON = Any\n",
            "from app.types import JSON\nx: JSON = 1\n",
        ),
        (
            "from typing import Any as A\n",
            "from app.types import A\nx: A = 1\n",
        ),
        (
            "from typing import Any\nJSON = Any\n",
            "from typing import Optional\nfrom app.types import JSON\nx: Optional[JSON] = None\n",
        ),
        (
            "from typing import Any\nJSON = Any\n",
            "from app.types import JSON\nx: dict[str, JSON] = {}\n",
        ),
        (
            "import typing\nJSON = typing.Any\n",
            "import app.types as t\nx: t.JSON = 1\n",
        ),
    ];
    for (definition, user) in found_uses {
        let (uses, _) = any_uses(&[init, types(definition), page(user)]);
        assert_eq!(uses, 1, "{definition} | {user}");
    }
    // Through two modules: `types` defines, `compat` re-exports, `page` uses.
    let chain = [
        init,
        types("from typing import Any\nJSON = Any\n"),
        ("src/app/compat.py", "from app.types import JSON as Json\n"),
        page("from app.compat import Json\nx: Json = 1\n"),
    ];
    assert_eq!(any_uses(&chain).0, 1);
    // A conditional alias cannot be followed exactly: no found use, the user is unproven.
    let conditional = [
        init,
        types("from typing import Any\nif FLAG:\n    JSON = Any\nelse:\n    JSON = int\n"),
        page("from app.types import JSON\nx: JSON = 1\n"),
    ];
    let (uses, hidden) = any_uses(&conditional);
    assert_eq!(uses, 0);
    assert!(hidden.contains("app.page"), "{hidden:?}");
    // A plain project alias of a class is proven, not hidden.
    let plain = [
        init,
        types("JSON = dict\n"),
        page("from app.types import JSON\nx: JSON = {}\n"),
    ];
    let (uses, hidden) = any_uses(&plain);
    assert_eq!((uses, hidden.contains("app.page")), (0, false));
}
