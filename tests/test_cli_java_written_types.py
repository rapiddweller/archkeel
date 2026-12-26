# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A Java type that a file names in full is a dependency. A name without proof stays open."""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from test_cli_java_imports import project

STOCK = """package shop.stock;
public class Stock { public static int value; public static class Part {} }"""


def verdict(core: Path, root: Path) -> tuple[str, list[int]]:
    frame = json.loads(command(core, root, "--json").stdout)["frame"]
    lines = [
        frame["locations"][site]["line"]
        for detail in frame["details"].get("BOUNDARY", [])
        for site in detail["evidence"]
    ]
    return frame["rules"]["BOUNDARY"][1], sorted(lines)


@pytest.mark.parametrize(
    ("directive", "body", "line"),
    [
        ("import static shop.stock.Stock.value;", "", 2),
        ("import static shop.stock.Stock.*;", "", 2),
        ("import static shop.stock.Stock.Part.*;", "", 2),
        ("import shop.stock.Stock.Part;", "", 2),
        ("import shop.stock.Stock.*;", "", 2),
        ("", "shop.stock.Stock s;", 3),
        ("", "shop.stock.Stock.Part s;", 3),
        ("", "Object s = new shop.stock.Stock();", 3),
        ("", "java.util.List<shop.stock.Stock> s;", 3),
        ("", "@shop.stock.Stock int s;", 3),
    ],
)
def test_a_type_named_in_full_is_a_dependency(
    release_core: Path, tmp_path: Path, directive: str, body: str, line: int
) -> None:
    project(tmp_path, directive, order_source=f"class Order {{ {body} }}", stock_source=STOCK)
    assert verdict(release_core, tmp_path) == ("FAIL", [line])


WRITTEN = [
    ("import static shop.stock.Stock.value;", ""),
    ("import shop.stock.Stock.Part;", ""),
    ("", "shop.stock.Stock s;"),
]


@pytest.mark.parametrize(("directive", "body"), WRITTEN)
@pytest.mark.parametrize(
    ("stock", "catalog"),
    [
        # Two files declare the name.
        (STOCK, STOCK),
        # The path and the package differ.
        ("package other; public class Stock {}", "package shop.api; class Catalog {}"),
        # A gap in the package can hide a second declaration.
        (STOCK, "package shop.stock; class Catalog { void f( }"),
        (STOCK, "package shop.stock; // \\u000aclass Stock {}"),
    ],
)
def test_a_name_without_one_declaration_stays_open(
    release_core: Path, tmp_path: Path, directive: str, body: str, stock: str, catalog: str
) -> None:
    project(
        tmp_path,
        directive,
        order_source=f"class Order {{ {body} }}",
        stock_source=stock,
        catalog_source=catalog,
    )
    assert verdict(release_core, tmp_path) == ("UNKNOWN", [])


@pytest.mark.parametrize(
    ("directive", "order"),
    [
        ("", "class Order { shop.api.Catalog.Part p; }"),
        ("", "class Order { Object p = new shop.api.Catalog.Part(); }"),
        ("", "class Order extends shop.api.Catalog.Part {}"),
        ("import static shop.api.Catalog.Part;", "class Order {}"),
        ("import static shop.api.Catalog.*;", "class Order { Part p; }"),
        ("import static shop.api.Catalog.make;", "class Order { Object o = make(); }"),
        ("import static shop.api.Catalog.value;", "class Order { int v = value; }"),
        ("import shop.api.Catalog.Part;", "class Order { Part p; }"),
        ("import shop.api.Catalog.*;", "class Order { Part p; }"),
        # The type itself closes no gap either.
        ("", "class Order { shop.api.Catalog c; }"),
    ],
)
def test_a_member_that_a_supertype_can_declare_keeps_its_gap(
    release_core: Path, tmp_path: Path, directive: str, order: str
) -> None:
    # `Catalog` inherits each member from the forbidden `Stock`; javac binds it there.
    project(
        tmp_path,
        directive,
        order_source=order,
        stock_source="package shop.stock;\npublic class Stock { public static int value = 1; "
        "public static class Part {} public static Object make() { return null; } }",
        catalog_source="package shop.api; public class Catalog extends shop.stock.Stock {}",
    )
    assert verdict(release_core, tmp_path) == ("UNKNOWN", [])


@pytest.mark.parametrize(
    ("directive", "order"),
    [
        ("import shop.stock.*;", "class Order { Stock s; }"),
        # A type `shop` in scope takes the place of the package `shop` (JLS 6.4.2).
        ("", "class Order<shop> { shop.stock.Stock s; }"),
        ("", "class Order { class shop {} shop.stock.Stock s; }"),
        ("import lib.shop;", "class Order { shop.stock.Stock s; }"),
        ("import lib.*;", "class Order { shop.stock.Stock s; }"),
        ("import static lib.Lib.*;", "class Order { shop.stock.Stock s; }"),
        ("", "class Order extends shop.api.Catalog { shop.stock.Stock s; }"),
        # An expression can name a variable, also an inherited one.
        ("", "class Order { int s = shop.stock.Stock.value; }"),
    ],
)
def test_a_name_that_another_name_can_hide_stays_open(
    release_core: Path, tmp_path: Path, directive: str, order: str
) -> None:
    project(
        tmp_path,
        directive,
        order_source=order,
        stock_source=STOCK,
        catalog_source="package shop.api; public class Catalog { public static class shop {} }",
    )
    assert verdict(release_core, tmp_path) == ("UNKNOWN", [])


SHOP = "static class shop { static class stock { static class Stock {} } }"


@pytest.mark.parametrize(
    ("directive", "order"),
    [
        # javac reads the escape as a line end, so the text up to `*/` is a comment.
        ("// \\u000a /*", "class Order { shop.stock.Stock s; }\n// */\nclass Rest {}"),
        ("// \\u000a /*\nimport shop.stock.Stock;\n// */", "class Order {}"),
        ("// \\u000a /*\nimport static shop.stock.Stock.value;\n// */", "class Order {}"),
        ("// \\u000a /*\nimport shop.stock.Stock.Part;\n// */", "class Order {}"),
        # The class `shop` behind the escape or the CR hides the package.
        ("", f"class Order {{ shop.stock.Stock s; // \\u000a {SHOP}\n }}"),
        ("", f"class Order {{ shop.stock.Stock s; // x\r {SHOP}\n }}"),
    ],
)
def test_a_file_with_hidden_code_links_no_written_type(
    release_core: Path, tmp_path: Path, directive: str, order: str
) -> None:
    project(tmp_path, directive, order_source=order, stock_source=STOCK)
    assert verdict(release_core, tmp_path) == ("UNKNOWN", [])


@pytest.mark.parametrize(("directive", "body"), WRITTEN)
def test_a_class_of_a_test_set_is_no_target(
    release_core: Path, tmp_path: Path, directive: str, body: str
) -> None:
    project(
        tmp_path,
        directive,
        order_source=f"class Order {{ {body} }}",
        stock_source="package shop.stock; class Other {}",
    )
    test = tmp_path / "src/test/java/shop/stock/Stock.java"
    test.parent.mkdir(parents=True)
    test.write_text(STOCK, encoding="utf-8")
    commit_tree(tmp_path)
    assert verdict(release_core, tmp_path) == ("UNKNOWN", [])
