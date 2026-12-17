# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check string-driven selection through the Python rule."""

from pathlib import Path

import pytest
from test_cli_native_python_imports import rows
from test_cli_python_profile_limits import CONSTRUCT, Plant, scanned


@pytest.mark.parametrize(
    "source",
    [
        'def dispatch(kind):\n    return 1 if kind == "client" else 0\n',
        'def dispatch(mode):\n    match mode:\n        case "fast": return 1\n    return 0\n',
        'def dispatch(value):\n    return 1 if value in {"a", "b"} else 0\n',
        'def dispatch(value):\n    return 1 if value.value == "a" else 0\n',
        (
            'def dispatch(value):\n    table = {"a": 1, "b": 2}\n'
            "    result = table.get(value)\n    if result: return result\n    return 0\n"
        ),
        (
            'def dispatch(value):\n    table = {"a": 1, "b": 2}\n'
            "    result = table[value]\n    if result: return result\n    return 0\n"
        ),
        (
            'def dispatch(value):\n    table = {"a": 1, "b": 2}\n'
            "    result = table.get(value)\n    if result == 1: return 1\n    return 0\n"
        ),
        (
            'def dispatch(value):\n    table = {"a": lambda: 1, "b": lambda: 2}\n'
            "    return table[value]()\n"
        ),
        (
            'table = {"a": lambda: 1, "b": lambda: 2}\n'
            "def dispatch(value):\n    return table[value]()\n"
        ),
        (
            'def dispatch(value):\n    table = {"a": lambda: 1, "b": lambda: 2}\n'
            "    handler = table[value]\n    return handler()\n"
        ),
        'def dispatch(k):\n    t: dict = {"a": int}\n    return t[k]()\n',
        'def dispatch(k):\n    t = {"a": int}\n    t: dict\n    return t[k]()\n',
        'def dispatch(k):\n    global t\n    t = {"a": int}\n    return t[k]()\n',
        (
            "def outer():\n    t = None\n    def inner(k):\n        nonlocal t\n"
            '        t = {"a": int}\n        return t[k]()\n    return inner\n'
        ),
        'def dispatch(k):\n    t = {"a": int}\n    alias = t\n    return alias[k]()\n',
        'def dispatch(k):\n    t = {"a": int}\n    f = t[k]\n    g = f\n    return g()\n',
        (
            'def dispatch(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    match handler():\n        case handler: return handler\n"
        ),
        (
            'def dispatch(k):\n    t = {"a": ValueError}\n    handler = t[k]\n'
            "    try: raise ValueError()\n    except type(handler()) as handler: return handler\n"
        ),
        (
            'def dispatch(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    def handler(value=handler()): return value\n"
        ),
        'def dispatch(k):\n    t = {"a": 1}\n    return ready or t[k] or action()\n',
        'def dispatch(k):\n    t = {"a": 1}\n    if ready and t[k]: return 1\n',
        'def outer():\n    def inner(k): return t[k]()\n    t = {"a": int}\n    return inner\n',
        'def outer(k):\n    t = {"a": int}\n    return lambda: t[k]()\n',
        't = {"a": int}\nclass C:\n    t = {1: int}\n    def run(self, k): return t[k]()\n',
        'def dispatch(k):\n    t = unused = {"a": int}\n    return t[k]()\n',
        'def dispatch(k):\n    t = unused = {"a": int}\n    return unused[k]()\n',
        'def dispatch(k):\n    t = {"a": int}\n    t = unused = t[k]\n    return unused()\n',
        'def dispatch(k):\n    t = {"a": "b"}\n    if t[k] == "b": return 1\n    return 0\n',
        (
            'def dispatch(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    if handler(): return 1\n    return 0\n"
        ),
        'def dispatch(k):\n    t = {"a": 0, 1: 1}\n    if t[k]: return 1\n    return 0\n',
        'def dispatch(k):\n    t = {"a": 0, 1: 1}\n    if t[f"{k}"]: return 1\n    return 0\n',
        (
            'def dispatch(k, flag):\n    t = {"a": 1}\n'
            "    if flag: return 0\n    elif t.get(k): return 1\n"
        ),
        'def dispatch(k):\n    t = {"a": 1}\n    while t.get(k): return 1\n',
        'def dispatch(k):\n    t = {"a": 1}\n    return 1 if t.get(k) else 0\n',
        'def dispatch(k):\n    t = {"a": 1}\n    assert t.get(k)\n',
        'def dispatch(k, items):\n    t = {"a": 1}\n    return [v for v in items if t.get(k)]\n',
        (
            'def dispatch(k, value):\n    t = {"a": 1}\n'
            "    match value:\n        case _ if t.get(k): return 1\n"
        ),
        'def dispatch(k):\n    t = {"a": int}\n    t = t[k]()\n    return t\n',
        'def dispatch(k):\n    t = {"a": int}\n    if t[k](): return 1\n    return 0\n',
        'def dispatch(k):\n    t = {"a": str}\n    return t[k]() == "b"\n',
        'def dispatch(k):\n    t = {"a": int}\n    handler = t[k]\n    handler = handler()\n',
        'def dispatch(k, pick):\n    t = {"a": 1}\n    t = pick(t[k])\n    return t\n',
        'def dispatch(k, pick):\n    t = {"a": 1}\n    t: dict = pick(t[k])\n    return t\n',
        (
            'def dispatch(k, y):\n    t = {"a": 1}\n'
            "    x = t.get(k) if t.get(k) else y\n    return x\n"
        ),
        (
            'def dispatch(k, items):\n    t = {"a": 1}\n    result = t.get(k)\n'
            "    if any(result for item in items): return 1\n    return 0\n"
        ),
        (
            'def dispatch(k):\n    t = {"a": [1]}\n    result = t.get(k)\n'
            "    if any(item for item in result): return 1\n    return 0\n"
        ),
    ],
)
def test_string_dispatch_counterexamples(release_core: Path, tmp_path: Path, source: str) -> None:
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"


@pytest.mark.parametrize(
    "source",
    [
        'data = {"a": 1, "b": 2}\n',
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    match int:\n        case handler: return handler()\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    match [int]:\n        case [*handler] if handler: return 1\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    match {1: int}:\n        case {**handler} if handler: return 1\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    try: raise ValueError()\n    except ValueError as handler:\n"
            "        if handler: return 1\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    for handler in [int]: return handler()\n"
        ),
        (
            'def use(k, context):\n    t = {"a": int}\n    handler = t[k]\n'
            "    with context as handler: return handler()\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    def handler(): return 1\n    return handler()\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    class handler: pass\n    return handler()\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    from builtins import bool as handler\n    return handler()\n"
        ),
        (
            'def use(k):\n    t = {"a": int}\n    handler = t[k]\n'
            "    import math as handler\n    if handler: return 1\n"
        ),
        (
            'def use(value):\n    table = {"a": 1}\n    table = {1: 1}\n'
            "    if table.get(value): return 1\n"
        ),
        (
            'def use(value):\n    table = {"a": 1}\n    table: dict = {1: 1}\n'
            "    if table.get(value): return 1\n"
        ),
        (
            'def use(value):\n    table = {"a": 1}\n    table = unused = {1: 1}\n'
            "    if unused.get(value): return 1\n"
        ),
        't = {"a": int}\ndef use(t, k): return t[k]()\n',
        't = {"a": int}\ndef use(k): return lambda t: t[k]()\n',
        't = {"a": int}\ndef use(k):\n    t = {1: int}\n    return t[k]()\n',
        't = {"a": int}\nk = 1\nclass C:\n    t = {1: int}\n    result = t[k]()\n',
        "def use(k):\n    t = {1: 1}\n    match t[k]:\n        case 1: return 1\n",
        (
            'def use(k):\n    t = {"a": int}\n    (handler := t[k])\n'
            "    handler = int\n    return handler()\n"
        ),
        'def use(k):\n    t = {"a": 1}\n    return ready and t.get(k)\n',
        (
            'def use(value):\n    table = {"a": 1}\n'
            "    for table in [{1: 1}]:\n        if table.get(value): return 1\n"
        ),
        'def use():\n    table = {"a": 0, 1: 1}\n    if table[1]: return 1\n',
        'def use():\n    table = {"a": 0, 1: 1}\n    if table.get(1): return 1\n',
        'def use():\n    table = {"a": 0, -1: 1}\n    if table[-1]: return 1\n',
        'def use():\n    table = {"a": 0, None: 1}\n    if table[None]: return 1\n',
        'def use():\n    table = {"a": 0, (1, 2): 1}\n    if table[1, 2]: return 1\n',
        'def use():\n    table = {"a": 0, ...: 1}\n    if table[...]: return 1\n',
        (
            'def use(k, items):\n    t = {"a": 1}\n    result = t.get(k)\n'
            "    if any(result for result in items): return 1\n"
        ),
    ],
)
def test_literal_dictionary_data_alone_is_not_dispatch(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "PASS"


def test_a_registered_audit_hook_does_not_prove_its_caller(
    release_core: Path, tmp_path: Path
) -> None:
    source = (
        "import sys\n"
        "def audit(event, args):\n    if event == 'open': return 1\n    return 0\n"
        "sys.addaudithook(audit)\n"
    )
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"


def test_dictionary_dispatch_with_repeated_local_names(release_core: Path, tmp_path: Path) -> None:
    source = (
        'def first(value):\n    table = {"a": 1}\n    result = table.get(value)\n'
        "    if result: return 1\n    return 0\n"
        'def second(value):\n    table = {"b": 2}\n    result = table.get(value)\n'
        "    if result: return 2\n    return 0\n"
    )
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"


def test_call_and_comparison_at_one_position_keep_both_locations(
    release_core: Path, tmp_path: Path
) -> None:
    source = 'def dispatch(k):\n    t = {"a": str}\n    return t[k]() == (\n        "b"\n    )\n'
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"
    frame = result["frame"]
    details = frame["details"]["NO-STRING-COMPARE"]
    assert len(details) == 1
    locations = [frame["locations"][item] for item in details[0]["evidence"]]
    assert {location["end_line"] for location in locations} == {3, 5}


@pytest.mark.parametrize(
    "source",
    [
        pytest.param(
            'def dispatch(value, flag):\n    table = {"a": 1}\n'
            "    if flag:\n        table = {1: 1}\n"
            "    result = table.get(value)\n    if result: return 1\n    return 0\n",
            id="conditional-rebinding",
            marks=pytest.mark.xfail(strict=True, raises=AssertionError, reason="#2705"),
        ),
        pytest.param(
            'def dispatch(k):\n    t = {"a": int}\n    return (handler := t[k])()\n',
            id="walrus-immediate",
        ),
        pytest.param(
            'def dispatch(k):\n    t = {"a": int}\n    (handler := t[k])\n    return handler()\n',
            id="walrus-later",
        ),
        pytest.param(
            't = {"a": int}\ndef dispatch(k): return t[k]()\n'
            'result = dispatch("a")\nt = {1: int}\n',
            id="call-before-rebinding",
            marks=pytest.mark.xfail(strict=True, raises=AssertionError, reason="#2705"),
        ),
        pytest.param(
            't = {"a": int}\nk = "a"\nclass C:\n    result = t[k]()\n    t = {1: int}\n',
            id="class-before-local",
        ),
        pytest.param(
            'def dispatch(k):\n    t = {"a": 1, "b": 2}\n'
            "    match t[k]:\n        case 1: return 1\n        case 2: return 2\n",
            id="match-subject",
        ),
    ],
)
def test_unobserved_dictionary_dispatch(release_core: Path, tmp_path: Path, source: str) -> None:
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] in {"FAIL", "UNKNOWN"}


def test_nested_class_reads_module_table_not_enclosing_class(
    release_core: Path, tmp_path: Path
) -> None:
    source = (
        't = {"a": int}\nk = "a"\nclass Outer:\n    t = {1: int}\n'
        "    class Inner:\n        result = t[k]()\n"
    )
    namespace: dict[str, object] = {}
    exec(compile(source, "counterexample.py", "exec"), namespace)
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        pytest.param(
            't = {"a": int}\nk = "a"\ndef outer():\n    t = {1: int}\n'
            "    class Inner:\n        global t\n        result = t[k]()\n"
            "    return Inner.result\nout = outer()\n",
            "FAIL",
            id="class-global",
        ),
        pytest.param(
            't = {1: int}\nk = 1\ndef outer():\n    t = {"a": int}\n'
            "    class Inner:\n        result = t[k]()\n        t = {1: int}\n"
            "    return Inner.result\nout = outer()\n",
            "PASS",
            id="class-later-assignment",
        ),
        pytest.param(
            't = {1: int}\nk = "a"\ndef outer():\n    t = {"a": int}\n'
            "    class Inner:\n        result = t[k]()\n"
            "    return Inner.result\nout = outer()\n",
            "FAIL",
            id="class-free-name",
        ),
    ],
)
def test_class_scope_lookup_follows_python(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    namespace: dict[str, object] = {}
    exec(compile(source, "counterexample.py", "exec"), namespace)
    assert namespace["out"] == 0
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == expected


def test_module_dispatch_with_an_unrelated_local_binding(
    release_core: Path, tmp_path: Path
) -> None:
    source = 'table = {"a": int}\ndef unrelated(table): pass\ndef dispatch(k): return table[k]()\n'
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"


def test_module_dispatch_with_a_later_table(release_core: Path, tmp_path: Path) -> None:
    source = 'def dispatch(k): return table[k]()\ntable = {"a": int}\n'
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"


@pytest.mark.parametrize("operator", ["and", "or"])
def test_dictionary_dispatch_in_short_circuit_operand(
    release_core: Path, tmp_path: Path, operator: str
) -> None:
    source = (
        f'def dispatch(k, action):\n    t = {{"a": 1}}\n    return t.get(k) {operator} action()\n'
    )
    compile(source, "counterexample.py", "exec")
    rule = {**CONSTRUCT, "id": "NO-STRING-COMPARE", "constructs": ["string_literal_compare"]}
    result = scanned(
        release_core, tmp_path, Plant({"src/app/client/page.py": source}, [rule], {}, {})
    )
    assert rows(result)["NO-STRING-COMPARE"] == "FAIL"
