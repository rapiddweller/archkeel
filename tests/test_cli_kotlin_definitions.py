# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish each named Kotlin type, function and constructor (#3098)."""

from contextlib import ExitStack
from pathlib import Path

import pytest
from test_cli_jvm_written_calls import project

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools

SPEC = """interface Spec {
    fun name(): String
    enum class Kind {
        FILE, TYPE;
        fun isFile() = this == FILE
    }
}
class Builder(val name: String) : Spec by base() {
    constructor() : this(fallback())
    fun build() = object : Runnable {
        override fun run() {}
    }
    companion object {
        fun of(name: String) = Builder(name)
    }
}
object Registry {
    annotation class Marker
}
fun String.toSpec() = Builder(this)
"""


def test_code_search_finds_each_named_definition(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "project"
    project(root, "kotlin", SPEC)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        rows = api.code_search("shop.Order", limit=50)["items"]
        calls = api.code_search("fallback", scope="calls", answer="complete")["items"]
        companion = api.code_search("Builder.Companion")["items"]
    found = {row["name"].removeprefix("shop.Order."): (row["kind"], row["line"]) for row in rows}
    assert found == {
        "Spec": ("class", 2),
        "Spec.name": ("method", 3),
        "Spec.Kind": ("class", 4),
        "Spec.Kind.isFile": ("method", 6),
        "Builder": ("class", 9),
        "Builder.constructor": ("method", 10),
        "Builder.build": ("method", 11),
        "Builder.companion": ("class", 14),
        "Builder.companion.of": ("method", 15),
        "Registry": ("class", 18),
        "Registry.Marker": ("class", 19),
        "toSpec": ("function", 21),
    }
    (constructor,) = [row["id"] for row in rows if row["name"].endswith(".constructor")]
    assert [row["caller"] for row in calls] == [constructor]
    assert "shop.Order.Builder.companion" in {row["name"] for row in companion}


# Valid Kotlin that the grammar reads as an expression (docs/known-limits.md).
@pytest.mark.parametrize(
    ("misread", "name"),
    [
        (
            "public sealed interface Response {\n    public companion object {\n"
            "        public fun of(): Response = Raw(1)\n    }\n}",
            "Response",
        ),
        ("@Marker\ninternal val String.first\n    get() = 1", "first"),
    ],
    ids=["class", "extension-property"],
)
def test_a_search_names_the_line_of_a_declaration_that_the_grammar_misreads(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, misread: str, name: str
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "project"
    text = f"class Before\n{misread}\nclass After {{\n    fun last() {{}}\n}}\n"
    project(root, "kotlin", text)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        answer = api.code_search(name, answer="complete")
        rows = api.code_search("shop.Order", limit=50)["items"]
        calls = [
            row
            for word in ("sealed", "companion", "Raw", "val")
            for row in api.code_search(word, scope="calls", answer="complete")["items"]
        ]
    assert "name_in_code_with_gaps" in answer["gaps"]
    # `project` writes the package before the text.
    line = text.split(name)[0].count("\n") + 2
    (gap,) = answer["coverage"]["collection_gaps"]
    assert gap["name_at"] == f"src/Order.kt:{line}"
    assert {row["name"].removeprefix("shop.Order.") for row in rows} == {
        "Before",
        "After",
        "After.last",
    }
    assert calls == []
