# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish each named Java type, method and constructor, and change no verdict (#3098)."""

import json
from contextlib import ExitStack
from pathlib import Path

import pytest
from test_cli_core_only_scan import command
from test_cli_java_imports import project

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools

CONNECTION = """package shop.orders;

public interface Connection {
    Connection url(String url);
    interface Request { default void send() {} }
    enum Method { GET { void hidden() {} }; boolean hasBody() { return false; } }
    class Failure {
        Failure() { this("none"); }
        Failure(String text) { report(); }
        Object body = new Object() { void anonymous() {} };
    }
    class Other { class Failure { void other() {} } }
    record Header(String name) { Header { check(); } }
    @interface Retry { int times(); }
}
"""


def test_code_search_finds_each_named_definition(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "project"
    root.mkdir()
    project(root, "", order_source=CONNECTION.split("\n", 1)[1])
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        rows = api.code_search("Connection", limit=50)["items"]
        found = {(row["name"].split(".Order.", 1)[1], row["line"]) for row in rows}
        calls = api.code_search("", scope="calls", answer="complete")["items"]
    constructors = {row["id"] for row in rows if row["name"].endswith(("Failure", "Header.Header"))}
    assert {name for name, _ in found} == {
        "Connection",
        "Connection.url",
        "Connection.Request",
        "Connection.Request.send",
        "Connection.Method",
        "Connection.Method.hasBody",
        "Connection.Failure",
        "Connection.Failure.Failure",
        "Connection.Other",
        "Connection.Other.Failure",
        "Connection.Other.Failure.other",
        "Connection.Header",
        "Connection.Header.Header",
        "Connection.Retry",
        "Connection.Retry.times",
    }
    assert len([name for name, _ in found if name == "Connection.Failure.Failure"]) == 2
    in_constructor = [row["expression"] for row in calls if row["caller"] in constructors]
    assert in_constructor == ["this", "report", "check"]


STOCK = """package shop.stock;
public class Stock { public static class Inner { public Inner() {} } }"""


@pytest.mark.parametrize(
    ("directive", "order", "options", "expected"),
    [
        ("import shop.stock.Stock.Inner;", "class Order {}", {}, "FAIL"),
        ("", "class Order { Object o = new shop.stock.Stock.Inner(); }", {}, "FAIL"),
        ("", "class Order {}", {"target": "shop.stock.Stock.Stock.Inner"}, "UNKNOWN"),
        ("", "class Order { interface In { void broken( } }", {}, "UNKNOWN"),
        ("import shop.stock.Stock;", "enum Order { A { void f() {} } }", {}, "FAIL"),
        ("", "interface Order { class Stock { Stock() {} } }", {}, "PASS"),
    ],
)
def test_a_published_member_type_closes_no_dependency(
    release_core: Path,
    tmp_path: Path,
    directive: str,
    order: str,
    options: dict[str, object],
    expected: str,
) -> None:
    project(tmp_path, directive, order_source=order, stock_source=STOCK, **options)
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == expected, frame["rules"]


@pytest.mark.parametrize(
    "order",
    [
        r"class Order { class \u0041b {} }",
        "class Order { class B { void f() {} void g() {} ",
        "class Order { class B { void f() {} void g() {}\n",
    ],
)
def test_two_gaps_at_one_place_do_not_refuse_the_scan(
    release_core: Path, tmp_path: Path, order: str
) -> None:
    project(tmp_path, "", order_source=order)
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert "frame" in result, result
    frame = result["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN"
    gaps = frame["verification"]["gaps"]
    assert any(gap["kind"] == "exception_gap" and gap["evidence"] for gap in gaps)
