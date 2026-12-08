# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the core's rule catalog into docs/rules.md."""

import argparse
import json
from collections.abc import Iterator
from pathlib import Path
from typing import TypedDict

from archkeel.cli.core_catalog import catalog_output

ROOT = Path(__file__).resolve().parents[1]
BEGIN = "<!-- BEGIN GENERATED RULE CATALOG -->"
END = "<!-- END GENERATED RULE CATALOG -->"


class RuleRow(TypedDict):
    kind: str
    need: str
    status: dict[str, str]
    decides_doors: bool
    window_kinds: list[str]


class Form(RuleRow):
    required: list[str]
    optional: list[str]
    since: str


class BuiltIn(RuleRow):
    id: str


class Declaration(TypedDict):
    id: str
    path: str
    need: str
    since: str
    required: list[str]
    optional: list[str]


class FieldVersion(TypedDict):
    field: str
    since: str


class Catalog(TypedDict):
    languages: list[str]
    contract_limits: dict[str, list[str]]
    contract_versions: list[str]
    rule_field_versions: list[FieldVersion]
    rules: list[Form]
    built_in: list[BuiltIn]
    declarations: list[Declaration]
    window_diagnoses: list[str]


def _words(values: list[str]) -> str:
    return ", ".join(f"`{value}`" for value in values) or "—"


def _table(catalog: Catalog) -> str:
    languages = catalog["languages"]
    common = set.intersection(*(set(rule["required"]) for rule in catalog["rules"]))
    limits = [
        f"- **{language}**: {', '.join(limit.replace('_', ' ') for limit in restrictions)}."
        for language, restrictions in catalog["contract_limits"].items()
        if restrictions
    ]
    lines = [
        BEGIN,
        "",
        "Regenerate this section with `uv run --locked python tools/rule_catalog.py --write`.",
        "",
        f"Every contract rule requires {_words(sorted(common))}.",
        "",
        "Limits on contract declarations:",
        "",
        *limits,
        "",
        "| Rule kind | Need | Since | "
        + " | ".join(languages)
        + " | Decides doors | Windows | Other required fields | Optional fields |",
        "| --- | --- | --- | "
        + " | ".join(["---"] * len(languages))
        + " | --- | --- | --- | --- |",
    ]
    rows: list[tuple[str, RuleRow, str, list[str], list[str]]] = [
        (rule["kind"], rule, rule["since"], rule["required"], rule["optional"])
        for rule in catalog["rules"]
    ]
    rows.extend((rule["id"], rule, "built-in", [], []) for rule in catalog["built_in"])
    for identifier, rule, since, required, optional in rows:
        status = [rule["status"][language].replace("_", " ") for language in languages]
        cells = [
            f"`{identifier}`",
            rule["need"],
            since,
            *status,
            "yes" if rule["decides_doors"] else "no",
            _words(rule["window_kinds"]),
            _words([field for field in required if field not in common]),
            _words(optional),
        ]
        lines.append("| " + " | ".join(cells) + " |")
    lines.extend(
        [
            "",
            "### Class C forms in the catalog",
            "",
            "| Form | Path | Need | Since | Required fields | Optional fields |",
            "| --- | --- | --- | --- | --- | --- |",
        ]
    )
    for record in catalog["declarations"]:
        cells = [
            f"`{record['id']}`",
            f"`{record['path']}`",
            record["need"],
            record["since"],
            _words(record["required"]),
            _words(record["optional"]),
        ]
        lines.append("| " + " | ".join(cells) + " |")
    lines.extend(["", END])
    return "\n".join(lines)


def artifacts(catalog: Catalog) -> Iterator[tuple[Path, str]]:
    """Yield docs/rules.md with the core's rule surface applied."""
    path = ROOT / "docs/rules.md"
    before, found, rest = path.read_text(encoding="utf-8").partition(BEGIN)
    _, end, after = rest.partition(END)
    if not found or not end:
        raise ValueError(f"{path}: missing catalog markers")
    yield path, before + _table(catalog) + after


def main() -> None:
    """Check the generated content, or write it with --write."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    catalog: Catalog = json.loads(catalog_output())
    generated = list(artifacts(catalog))
    drift = []
    for path, expected in generated:
        if path.read_text(encoding="utf-8") != expected:
            if args.write:
                path.write_text(expected, encoding="utf-8")
            else:
                drift.append(str(path.relative_to(ROOT)))
    if drift:
        parser.exit(1, "Regenerate the rule catalog in: " + ", ".join(drift) + "\n")


if __name__ == "__main__":
    main()
