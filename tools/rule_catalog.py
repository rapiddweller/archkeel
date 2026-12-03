# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the core's rule catalog into the current contract schema and docs/rules.md."""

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


class Values(TypedDict, total=False):
    const: str
    enum: list[str]


class Definition(TypedDict, total=False):
    properties: dict[str, Values]
    required: list[str]


class Rules(TypedDict):
    items: dict[str, list[dict[str, str]]]


class Properties(TypedDict):
    schema_version: Values
    rules: Rules


Schema = TypedDict("Schema", {"$defs": dict[str, Definition], "properties": Properties})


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


def _kind(field: Values) -> str | None:
    if "const" in field:
        return field["const"]
    values = field.get("enum", [])
    return values[0] if len(values) == 1 else None


def schema_with_catalog(source: str, catalog: Catalog) -> str:
    """Generate the rule list and required fields, preserving the schema's field value types."""
    schema: Schema = json.loads(source)
    versions = catalog["contract_versions"]
    version_field = schema["properties"]["schema_version"]
    schema_versions = version_field["enum"] if "enum" in version_field else [version_field["const"]]
    last = max(versions.index(version) for version in schema_versions)
    gates = {
        gate["field"]: versions.index(gate["since"]) for gate in catalog["rule_field_versions"]
    }
    forms = {
        rule["kind"]: rule for rule in catalog["rules"] if versions.index(rule["since"]) <= last
    }
    references = {}
    for name, definition in list(schema["$defs"].items()):
        properties = definition.get("properties", {})
        kind = _kind(properties.get("kind", {}))
        if kind is None:
            continue
        if kind not in forms:
            del schema["$defs"][name]
            continue
        rule = forms.pop(kind)
        fields = set(rule["required"]) | {
            field for field in rule["optional"] if gates.get(field, 0) <= last
        }
        if fields != properties.keys():
            difference = ", ".join(sorted(fields.symmetric_difference(properties)))
            raise ValueError(f"{kind}: rule fields differ from the core: {difference}")
        required = dict.fromkeys(rule["required"])
        definition["required"] = [
            field
            for field in dict.fromkeys([*definition.get("required", []), *required])
            if field in required
        ]
        path = f"#/$defs/{name}"
        references[path] = {"$ref": path}
    if forms:
        raise ValueError(f"missing rule definitions: {', '.join(sorted(forms))}")
    items = schema["properties"]["rules"]["items"]
    order = dict.fromkeys([*(ref["$ref"] for ref in items["oneOf"]), *references])
    items["oneOf"] = [references[path] for path in order if path in references]
    if schema == json.loads(source):
        return source
    return json.dumps(schema, indent=2, ensure_ascii=False) + "\n"


def artifacts(catalog: Catalog) -> Iterator[tuple[Path, str]]:
    """Yield the current schema and docs with the core's rule surface applied."""
    path = ROOT / "schema" / "architecture-contract.schema.json"
    try:
        yield path, schema_with_catalog(path.read_text(encoding="utf-8"), catalog)
    except ValueError as error:
        raise ValueError(f"{path.name}: {error}") from error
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
