// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeSet;

use archkeel_facts::ConstructFact;

use crate::survey::support::Construct;
use crate::survey::targets::tests::surveyed;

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
            "unused = hidden = __import__\n",
            "from app.helper import hidden\nvalue = hidden('os')\n",
            "dynamic_import",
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
            "a, b = (c := hasattr), c\n",
            "from app.helper import b\nvalue = b(item, 'x')\n",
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
        (
            "[a, b] = [*prefix, hasattr]\n",
            "from app.helper import b\nvalue = b(item, 'x')\n",
            "hasattr",
        ),
        (
            "[a, b, c] = [*prefix, hasattr]\n",
            "from app.helper import c\nvalue = c(item, 'x')\n",
            "hasattr",
        ),
        (
            "[a, b, c] = [*prefix, hasattr, 1]\n",
            "from app.helper import a\nvalue = a(item, 'x')\n",
            "hasattr",
        ),
        (
            "[clean, b, c] = [1, *prefix, hasattr]\n",
            "from app.helper import c\nvalue = c(item, 'x')\n",
            "hasattr",
        ),
        (
            "[a, *mid, b] = [1, hasattr, *rest]\n",
            "from app.helper import b\nvalue = b(item, 'x')\n",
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
fn unrelated_shadowed_or_scoped_assignments_do_not_expose_constructs() {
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
        (
            "f = lambda: (hidden := hasattr)\n",
            "from app.helper import hidden\nvalue = hidden(item, 'x')\n",
        ),
        (
            "[clean, b, c] = [1, *prefix, hasattr]\n",
            "from app.helper import clean\nvalue = clean(item, 'x')\n",
        ),
        (
            "[a, b] = [*prefix, clean_fn]\n",
            "from app.helper import a, b\n",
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

#[test]
fn calls_keep_the_written_alias_owner_and_site() {
    use archkeel_facts::vocab::Signal;
    use archkeel_facts::{CommonData, FactData};

    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        (
            "src/app/m.py",
            concat!(
                "from typing import cast as narrow\n",
                "from importlib import import_module as load\n",
                "def f(x):\n",
                "    narrow(int, x)\n",
                "    load(x)\n",
                "    setattr(x, '__dict__', {})\n",
            ),
        ),
    ]);
    assert_eq!(found.signals.len(), 2);
    for (name, signal, line) in [
        ("narrow", Signal::CastCall, 4),
        ("load", Signal::DynamicImport, 5),
    ] {
        let row = found
            .signals
            .iter()
            .find(|r| r.data.wire_kind() == signal.as_str())
            .unwrap();
        let data = row.data.data();
        assert_eq!(data.signal, signal);
        assert_eq!(data.expression.as_deref(), Some(name));
        assert_eq!(data.owner, "app.m.f");
        assert!(found
            .evidence
            .iter()
            .any(|e| e.id == row.evidence_ids[0] && e.line == line && e.column == 4));
    }
    for (tag, col) in [("dunder_dict", 15), ("setattr", 4)] {
        let row = found
            .constructs
            .iter()
            .find(|row| row.title == format!("app.m.f uses {tag}"))
            .unwrap();
        assert!(found
            .evidence
            .iter()
            .any(|e| e.id == row.evidence_ids[0] && e.line == 6 && e.column == col));
    }
}
