# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check written imports and guard unproved Java references without a build."""

import json
from contextlib import ExitStack
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools


def project(
    root: Path,
    directive: str,
    *,
    language: str = "java",
    order_source: str = "class Order {}",
    stock_source: str = "package shop.stock;\npublic class Stock {}",
    catalog_source: str = "package shop.api; public class Catalog {}",
    **options: object,
) -> None:
    for folder, name, text in (
        ("orders", "Order", f"package shop.orders;\n{directive}\n{order_source}"),
        ("stock", "Stock", stock_source),
        ("api", "Catalog", catalog_source),
    ):
        src = root / "src" / folder
        src.mkdir(parents=True)
        extension = "kt" if language == "kotlin" else "java"
        (src / f"{name}.{extension}").write_text(text, encoding="utf-8")
    (root / "archkeel.toml").write_text(
        f'[scan]\nlanguage = "{language}"\nroots = ["src"]\nnamespace = "shop"\n', encoding="utf-8"
    )
    rule = {
        "id": "BOUNDARY",
        "kind": "forbidden_dependency",
        "source": "shop.orders",
        "target": "shop.stock",
        "include_type_checking": True,
        "decided_by": "architect",
        "rationale": "Order code must import the public catalogue.",
        "provenance": ["archkeel.toml"],
        **options,
    }
    contract = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "decided_by": "architect",
        "responsibilities": ["Process orders."],
        "modules": ["shop.orders.Order", "shop.stock.Stock", "shop.api.Catalog"],
        "rules": [rule],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)


@pytest.mark.parametrize(
    ("directive", "expected"),
    [
        ("import shop.stock.Stock;", "FAIL"),
        ("import shop.stock.Stock;\nclass Broken { void f( }", "FAIL"),
        ("import shop.stock.Stock;\nimport java.util.List;", "FAIL"),
        ("import shop.api.Catalog;", "PASS"),
        ("", "PASS"),
        ("// import shop.stock.Stock;", "PASS"),
        ("// comment\rimport shop.stock.Stock;", "UNKNOWN"),
        ("import shop.stock.Stock;\n// other\rclass Hidden {}", "FAIL"),
        ("import shop.stock.*;", "UNKNOWN"),
        ("import shop./* comment */stock.Stock;", "UNKNOWN"),
        ("import static shop.stock.Stock.value;", "FAIL"),
        ("import shop.stock.Missing;", "UNKNOWN"),
        ("import java.util.List;", "UNKNOWN"),
        (r"// \u000a import shop.stock.Stock;", "UNKNOWN"),
        (r"/* \u002a/ import shop.stock.Stock; */", "UNKNOWN"),
        (r"// \u005c\\u000a import shop.stock.Stock;", "UNKNOWN"),
        (r"/* \u005c\\u002a/ import shop.stock.Stock; /* */", "UNKNOWN"),
        (r"/* caf\u00e9 */ import shop.stock.Stock;", "FAIL"),
        (r"/* \u0041 */ import shop.api.Catalog;", "PASS"),
        ("import shop.stock.;", "UNKNOWN"),
    ],
)
def test_direct_imports(release_core: Path, tmp_path: Path, directive: str, expected: str) -> None:
    project(tmp_path, directive)
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert "frame" in result, result
    frame = result["frame"]
    assert frame["rules"]["BOUNDARY"][1] == expected, frame["rules"]
    if expected == "UNKNOWN":
        assert any(
            site["path"] == "src/orders/Order.java"
            for gap in frame["verification"]["gaps"]
            for site in gap["locations"]
        )
    if expected == "FAIL":
        sites = [
            frame["locations"][site]
            for detail in frame["details"]["BOUNDARY"]
            for site in detail["evidence"]
        ]
        assert [(site["path"], site["line"]) for site in sites] == [("src/orders/Order.java", 2)]


@pytest.mark.parametrize(
    ("order_source", "expected"),
    [
        ("class Order { Object s = new shop.stock.Stock(); }", "FAIL"),
        ("class Order { shop.stock.Stock s; }", "FAIL"),
        ("class Order extends shop.stock.Stock {}", "FAIL"),
        # A variable can hide the package in an expression.
        ("class Order { void f() { shop.stock.Stock.create(); } }", "UNKNOWN"),
        ("@shop.stock.Stock class Order {}", "FAIL"),
    ],
)
@pytest.mark.parametrize("directive", ["", "import shop.api.Catalog;"])
def test_a_qualified_use_needs_no_import(
    release_core: Path, tmp_path: Path, directive: str, order_source: str, expected: str
) -> None:
    project(tmp_path, directive, order_source=order_source)
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == expected
    if expected == "FAIL":
        (detail,) = frame["details"]["BOUNDARY"]
        (site,) = detail["evidence"]
        where = frame["locations"][site]
        assert (where["path"], where["line"]) == ("src/orders/Order.java", 3)
        assert detail["target"] == "shop.stock.Stock"
        return
    assert any(
        "shop.stock.Stock" in gap["reason"]
        and site["path"] == "src/orders/Order.java"
        and site["line"] == 3
        and site["column"] == order_source.index("shop.stock.Stock")
        for gap in frame["verification"]["gaps"]
        for site in gap["locations"]
    )


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("Stock s;", "UNKNOWN"),
        ("void f() { Stock.create(); }", "UNKNOWN"),
        ("String s;", "PASS"),
    ],
)
def test_a_package_can_cross_a_file_boundary(
    release_core: Path, tmp_path: Path, body: str, expected: str
) -> None:
    project(
        tmp_path,
        "",
        order_source=f"class Order {{ {body} }}",
        stock_source="package shop.orders; public class Stock {}",
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == expected
    if expected == "UNKNOWN":
        (gap,) = frame["verification"]["gaps"]
        assert "shop.orders.Stock" in gap["reason"]
        assert gap["locations"][0]["line"] == 3


DEPENDENCY, DECLARATION = "collection_gap", "exception_gap"


@pytest.mark.parametrize(
    ("declaration", "published", "gaps", "expected"),
    [
        ("interface Order { String value(); }", {"Order", "Order.value"}, set(), "PASS"),
        ("class Order { Order() {} }", {"Order", "Order.Order"}, set(), "PASS"),
        (
            "interface Order { shop.stock.Stock value(); }",
            {"Order", "Order.value"},
            {(DEPENDENCY, 18)},
            "FAIL",
        ),
        (
            "class Order { Order() { new shop.stock.Stock(); } }",
            {"Order", "Order.Order"},
            {(DEPENDENCY, 28)},
            "FAIL",
        ),
        (
            "interface Order { void broken( }",
            {"Order"},
            {(DEPENDENCY, 18), (DECLARATION, 18)},
            "UNKNOWN",
        ),
    ],
)
def test_symbol_coverage_is_independent_of_written_dependencies(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    declaration: str,
    published: set[str],
    gaps: set[tuple[str, int]],
    expected: str,
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "project"
    root.mkdir()
    project(root, "", order_source=declaration)
    frame = json.loads(command(release_core, root, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == expected
    assert frame["rules"]["FIXED-RUNTIME-LOAD"][1] == "UNKNOWN"
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN"
    found = frame["verification"]["gaps"]
    assert all(gap["evidence"] for gap in found)
    assert {
        (gap["kind"], site["path"], site["line"], site["column"])
        for gap in found
        for site in gap["locations"]
    } == {(kind, "src/orders/Order.java", 3, column) for kind, column in gaps}
    if expected == "UNKNOWN":
        assert any("BOUNDARY" in gap.get("affected_rules", ()) for gap in found)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        rows = api.code_search("shop.orders.Order")["items"]
    assert {row["name"].removeprefix("shop.orders.Order.") for row in rows} == published


def test_text_and_comments_are_not_dependencies(release_core: Path, tmp_path: Path) -> None:
    project(
        tmp_path,
        "/* @shop.stock.Stock */",
        order_source='class Order { String s = "shop.stock.Stock"; } // shop.stock.Stock.create()',
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "PASS"
    assert not frame["verification"]["gaps"]


def test_each_unproved_directive_and_parser_error_has_its_own_site(
    release_core: Path, tmp_path: Path
) -> None:
    first = "import static shop.stock.Stock.create;"
    second = "import shop.stock.*;"
    project(tmp_path, f"{first}\n{second}\nclass Broken {{ void f( }}")
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "FAIL"
    gaps = frame["verification"]["gaps"]
    # The static import names one file, so it is the violation. A supertype can declare the member,
    # so the gap stays.
    (detail,) = frame["details"]["BOUNDARY"]
    (site,) = detail["evidence"]
    assert (frame["locations"][site]["line"], detail["target"]) == (2, "shop.stock.Stock")
    for line, written in [(2, first), (3, second), (4, "Parser recovery")]:
        assert any(
            written in gap["reason"] and site["line"] == line
            for gap in gaps
            for site in gap["locations"]
        )


def test_a_known_violation_survives_an_unproved_multiline_reference(
    release_core: Path, tmp_path: Path
) -> None:
    project(
        tmp_path, "import shop.stock.Stock;", order_source="class Order { shop.stock.\nStock s; }"
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "FAIL"
    (gap,) = frame["verification"]["gaps"]
    (position,) = gap["locations"]
    assert (position["line"], position["end_line"], position["column"]) == (3, 4, 14)


def test_a_matching_path_alone_cannot_prove_the_target(release_core: Path, tmp_path: Path) -> None:
    project(
        tmp_path, "import shop.stock.Stock;", stock_source="package other; public class Stock {}"
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN"


@pytest.mark.parametrize(
    "option", [{"target_symbol": "value"}, {"indirect": True}, {"target_kind": "import_namespace"}]
)
def test_unsupported_selectors_are_refused(
    release_core: Path, tmp_path: Path, option: dict
) -> None:
    project(tmp_path, "import shop.stock.Stock;", **option)
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert result["outcome"] == "command_refused"
    assert "BOUNDARY" in result["refusal"]["message"]
    assert "direct module imports only" in result["refusal"]["message"]


def test_duplicate_declaration_is_ambiguous(release_core: Path, tmp_path: Path) -> None:
    project(
        tmp_path,
        "import shop.stock.Stock;",
        stock_source="package shop.stock; class Stock {} class Stock {}",
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN"


def test_kotlin_still_refuses_dependency_rules(release_core: Path, tmp_path: Path) -> None:
    project(tmp_path, "import shop.stock.Stock", language="kotlin")
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert "Kotlin does not support these rule kinds: BOUNDARY" in result["refusal"]["message"]


@pytest.mark.parametrize("package", ["shop.stock", "shop .stock"])
def test_a_second_file_claiming_the_name_blocks_a_link(
    release_core: Path, tmp_path: Path, package: str
) -> None:
    project(
        tmp_path, "import shop.stock.Stock;", catalog_source=f"package {package}; class Stock {{}}"
    )
    result = json.loads(command(release_core, tmp_path, "--json").stdout)
    assert result["frame"]["rules"]["BOUNDARY"][1] == "UNKNOWN"


@pytest.mark.parametrize(
    "other",
    [
        "package shop.api; class Catalog {}",
        "package shop. api; class Catalog {}",
        "package shop./* note */api; class Catalog {}",
        r"package shop.api; // \u000aclass Catalog {}",
        "package shop.api; // comment\rclass Catalog {}",
        r"// \u000apackage shop.api; class Catalog {}",
        "package shop.api; class Broken { void f( }",
    ],
)
def test_an_obscured_duplicate_cannot_prove_an_allowed_import(
    release_core: Path, tmp_path: Path, other: str
) -> None:
    project(tmp_path, "import shop.api.Catalog;", stock_source=other)
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN"
    assert any(
        site["path"] == "src/orders/Order.java" and site["line"] == 2
        for gap in frame["verification"]["gaps"]
        for site in gap["locations"]
    )


@pytest.mark.parametrize(
    ("stock_source", "expected"),
    [
        (r'package shop.stock; public class Stock { String s = "caf\u00e9"; }', "FAIL"),
        (r'package shop.stock; public class Stock { String s = "\u0022 + \u0022"; }', "UNKNOWN"),
    ],
)
def test_only_an_escape_that_can_change_a_token_hides_a_package(
    release_core: Path, tmp_path: Path, stock_source: str, expected: str
) -> None:
    project(tmp_path, "import shop.stock.Stock;", stock_source=stock_source)
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == expected


def test_crlf_and_package_comments_keep_the_link_and_line(
    release_core: Path, tmp_path: Path
) -> None:
    project(
        tmp_path,
        "// comment\r\nimport shop.stock.Stock;",
        stock_source="package shop./* note */stock; class Stock {}",
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "FAIL"
    (detail,) = frame["details"]["BOUNDARY"]
    (site,) = detail["evidence"]
    assert frame["locations"][site]["line"] == 3


def test_a_hidden_declaration_in_another_package_cannot_duplicate_the_target(
    release_core: Path, tmp_path: Path
) -> None:
    project(
        tmp_path,
        "import shop.api.Catalog;",
        stock_source=r"package shop.stock; // \u000aclass Catalog {}",
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "PASS"
    assert any(
        site["path"] == "src/stock/Stock.java"
        for gap in frame["verification"]["gaps"]
        for site in gap["locations"]
    )


def test_unrelated_import_gap_is_visible_but_outside_the_rule(
    release_core: Path, tmp_path: Path
) -> None:
    project(
        tmp_path,
        "import shop.api.Catalog;",
        catalog_source="package shop.api;\nimport java.util.List;\npublic class Catalog {}",
    )
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "PASS"
    assert any(
        site["path"] == "src/api/Catalog.java" and site["line"] == 2
        for gap in frame["verification"]["gaps"]
        for site in gap["locations"]
    )


def test_repeated_imports_keep_both_locations(release_core: Path, tmp_path: Path) -> None:
    project(tmp_path, "import shop.stock.Stock;\nimport shop.stock.Stock;")
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BOUNDARY"][1] == "FAIL"
    sites = [
        frame["locations"][site]
        for detail in frame["details"]["BOUNDARY"]
        for site in detail["evidence"]
    ]
    assert sorted(site["line"] for site in sites) == [2, 3]
