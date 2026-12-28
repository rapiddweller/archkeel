# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The user vocabulary: what a machine word means in plain text (AD-432).

The JSON keeps the machine codes. The text names what happened in plain words and never prints an
internal code, an issue or decision number, or a path that the user did not type.
"""

from __future__ import annotations

import json
import re
import sys
from collections.abc import Mapping
from enum import StrEnum
from pathlib import Path
from typing import Final

from ..exchange.core_edit_schema import edit_operations, identifier_formats
from ..exchange.core_json import GapAction

#: Why a rule is UNKNOWN, in the words of a reader.
UNKNOWN_CAUSES: Final = {
    "scope_incomplete": "the scan has gaps, so the rule cannot be proven",
    "no_receipt": "the core has no proof for the rule",
    "undecided": "some assessments are not decided",
    "ownership_blocker": "a module has no single owner",
    "no_decided_rule": "the contract has no rule that the core decides",
}


def unknown_cause(why: object) -> str:
    """Plain explanation for a core `WhyUnknown` key (SPOT shared with `core_verdict_view`)."""
    return UNKNOWN_CAUSES.get(str(why), "evidence is missing")


#: What a reader can do about a gap whose kind has more than one answer (#1963).
_GAP_ACTIONS: Final[dict[str, str]] = {
    GapAction.NO_IMPORT_FOUND: "no import found: delete the entry or name the importer",
    GapAction.IMPORT_SEEN: "import seen, no proven use: read the import or delete the entry",
    GapAction.ROUTE_HELD: "route held, not proven: read the cause; the entry may be in use",
}
#: A gap of the collector, in the words of a reader. A kind that is not here is spelled out.
GAP_KINDS: Final = {
    "source_resolution_gap": "a name or import that the scan cannot resolve",
    "reexport_ambiguity": "a re-export that names more than one target",
    "import_system_change": "code that changes the import system while it runs",
    "dynamic_import": "an import that is computed while the code runs",
    "reflection": "code that reads or writes names while it runs",
    "rule_kind_not_ported": "a rule kind that the core does not decide yet",
    "boundary_type_position": "a type at a declared boundary that cannot be resolved",
    "contract_refused": "the contract file cannot be read",
    "producer_not_verified": "a scan result that the core cannot verify",
    "implicit_test_exclusion": "test files left out by default, so the verdict is held",
    "responsibility.missing": "a component without a written responsibility",
    "rationale.placeholder": "a rationale that is still a placeholder",
    "unused_allowance": "an exception of a rule that matches nothing (it protects nothing)",
    "trojan_horse_reach.declared": (
        "a trojan horse whose reach the contract declares (a premise, not a proof)"
    ),
    "trojan_horse_reach.unmatched": (
        "a declared trojan horse reach that matches no trojan horse of the scan (the name is the "
        "text that the collector prints, not the name that an import binds)"
    ),
    "trojan_horse_reach.ambiguous": (
        "a declared trojan horse reach that matches more than one trojan horse"
    ),
    "trojan_horse_reach.repeated": "a trojan horse with more than one declared reach",
    "trojan_horse_reach.invalid": "a declared trojan horse reach that cannot apply",
    "trojan_horse_reach.inside": "a declared trojan horse reach in an inside contract",
}
#: What to do after a refusal, by the kind of the refusal (the JSON keeps the machine kind).
FIXES: Final = {
    "collection_refused": "read the problem above, correct that file or option, and run again.",
    "request_mismatch": "run again; a file or the Git state changed while the scan ran.",
    "invalid_input": "run `archkeel --help` or `archkeel <command> --help` for the options.",
    "io_error": "check that the path exists and that you may write there.",
    "core_binary_not_found": "install a build of archkeel that includes its core, or build it.",
    "not_on_this_development_line": "use the release named above, or leave this option out.",
    "core_error": "run again; if it repeats, keep the output and report it with the version.",
    "internal_error": "run again with --verbose and report what it prints; it is a fault.",
    "parse_work_limit": (
        "the file is larger or deeper than the scan reads; split it, or leave it out of the scan "
        "roots."
    ),
}


class _RefusedPart(StrEnum):
    """Named collection refusals (`src/engine/collection/runner/src`, AD-735).

    A collector refusal reads `<part>: <reason>` once the machine prefix is removed. A test reads
    the Rust sources, so that each part that can reach the user is here.
    """

    BUILD = "build"
    COLLECTOR = "collector"
    CONFIG = "config"
    CONTRACT = "contract"
    DIRTY = "dirty"
    GIT_HEAD = "git head"
    PARSE_WORK = "parse work"
    PROFILE = "profile"
    REQUEST = "request"
    ROOT = "root"
    SCAN = "scan"
    SYSTEM = "system"
    TYPE_REACH = "type reach"
    WORK_BUDGET = "work budget"


def _refused_part(message: str) -> _RefusedPart | None:
    """The part that a collector refusal names before its first colon, or `None`."""
    head, colon, _ = message.partition(":")
    try:
        return _RefusedPart(head.strip().lower()) if colon else None
    except ValueError:
        return None


#: What to do for a refusal of a part of the scan.
PART_FIXES: Final = {
    _RefusedPart.CONFIG: (
        "create archkeel.toml (`archkeel init` drafts one), pass --config PATH, "
        "or run `archkeel studio --discovery`."
    ),
    _RefusedPart.ROOT: "run inside a Git work tree, or pass --root PATH to one.",
    _RefusedPart.CONTRACT: ("check that the root node `.archkeel.json` exists below the root."),
    _RefusedPart.SYSTEM: "check the part configurations of the system and its contract tree.",
    _RefusedPart.TYPE_REACH: "set ARCHKEEL_FACTS_CACHE to a directory that the scan can write.",
}
#: What to do for a refused configuration, by the words of its cause (#1708, first match wins).
_SELECT_PROJECT: Final = (
    "select one project with `archkeel studio PATH` or specify its scope in archkeel.toml."
)
_CONFIG_FIXES: Final = (
    ("no deterministic single-language project", _SELECT_PROJECT),
    ("ambiguous project layout", _SELECT_PROJECT),
    ("RETIRED FORMAT: scan.", "delete that retired key from [scan], then run again."),
    ("cannot read", PART_FIXES[_RefusedPart.CONFIG]),
    ("is not a directory or file", "create that folder, or correct `roots` under [scan]."),
    ("is not a file", "create that file, or correct its path under [scan]."),
)


def _config_fix(message: str) -> str:
    """The fix of a refused configuration: a missing file that it names is not a missing
    configuration."""
    found = (fix for words, fix in _CONFIG_FIXES if words in message)
    return next(
        found,
        "correct that key of [scan]; run `archkeel validate --help` or `archkeel init` for the "
        "configuration format.",
    )


#: What to do for a refusal whose message names a cause of the file system (first match wins).
CAUSE_WORD_FIXES: Final = (
    ("file or folder not found", "check the path and run again."),
    ("permission denied", "check the permissions of that path, or pass another path."),
)
_OS_ERRORS: Final = (
    (re.compile(r"\s*\(os error \d+\)"), ""),
    (re.compile(r"\[Errno \d+\]\s*"), ""),
    (re.compile(r"No such file or directory", re.I), "file or folder not found"),
    (re.compile(r"Permission denied", re.I), "permission denied"),
    (re.compile(r"Is a directory", re.I), "it is a folder"),
    (
        re.compile(r"(?<!is )(?<!is not a )\bNot a directory(?! or file)\b", re.I),
        "a part of the path is not a folder",
    ),
)


_CONTRACT_FILE: Final = re.compile(
    r"^contract: (?:directory contract: )?"
    r'(?:"(?P<quoted>[^"]+)"|(?P<plain>[^\s"]+)): (?P<cause>.+)$'
)


def _contract_edit(message: str) -> str | None:
    """`edit <file>: <what to write>` for a refused contract file that the message names."""
    found = _CONTRACT_FILE.match(message)
    if found is None:
        return None
    path = found["quoted"] or found["plain"]
    if not path.endswith(".json"):
        return None
    return f"edit {path}: {contract_fix(found['cause'])}"


def fix_for(kind: str, message: str) -> str | None:
    """What to do after a refusal: a refused scan by the part its message names, else by kind."""
    if kind == "collection_refused":
        if (edit := _contract_edit(message)) is not None:
            return edit
        part = _refused_part(message)
        if part is _RefusedPart.CONTRACT and "RETIRED FORMAT" in message:
            # The refusal names its own next step. A retired contract file is no missing file.
            return None
        if part is _RefusedPart.CONFIG:
            return _config_fix(message)
        if part in PART_FIXES:
            return PART_FIXES[part]
        lowered = message.lower()
        for words, fix in CAUSE_WORD_FIXES:
            if words in lowered:
                return fix
    if kind == "io_error" and "init replaces none" in message:
        # WHY: existing-contract refusals from `init` carry `IO_ERROR` because of `FileExistsError`,
        # so telling the user to check write permissions misleads them away from `--out`.
        return (
            "review or remove the existing files in that folder, "
            "or pass --out FOLDER to draft into another folder."
        )
    return FIXES.get(kind)


#: Machine words inside a reason of the core, in the words of a reader.
REASON_WORDS: Final = {
    "unresolved_name": "name not resolved",
    "external_type": "type from outside the scan",
    "scope_incomplete": "the scan has gaps",
    # AD-802 (#1523): the remedy of a late class annotation, in the words of a Python project.
    "lazy_class_namespace": "lazy class annotation",
    "narrow the version range of the project, make the annotations strings": (
        "narrow requires-python below 3.14, add `from __future__ import annotations`"
    ),
}
_NOT_FOUND: Final = re.compile(r"project_module_not_found: (\S+)")
_HYGIENE: Final = re.compile(r"contract hygiene [a-z_.]+: ")
_NUMBERS: Final = re.compile(r"\s*\((?:#|AD-)\d+(?:[^)]*)\)|\bAD-\d+\b|\s#\d+\b")
_PREFIXES: Final = ("collect: unsupported: ", "unsupported: ")


_REQUIRES: Final = (
    '{"component": "model", "rationale": "why this part uses the other", "through": []}'
)
_CONTRACT_GUIDE: Final = "run `archkeel contract edit --help` or `archkeel rules`"
_JSON_AT: Final = re.compile(r"line (\d+) column (\d+)")
_SHAPES: Final = re.compile(r"^(?P<path>\S+) must be (?P<what>.+)$")


def contract_operations(initial_revision: str) -> str:
    """Format the edit catalogue for both CLI help and MCP."""
    rows = ["typed edit operations (`edit` JSON object; unknown fields are refused):"]
    for entry in edit_operations(initial_revision):
        rows.append(f"  {entry['op']:<32} {entry['shape']} {entry.get('note', '')}".rstrip())
    rows.append("\nidentifier formats:")
    rows.extend(f"  {key}: {value}" for key, value in identifier_formats().items())
    rows.extend(
        [
            "  through: [] grants no operations.",
            "  A whole interface grants its active operations, including future ones,",
            "  and only that provider interface's explicit optional uses groups.",
            "  An explicit operation grants no uses group. Do not overlap selectors.",
            "  An interface can have operations: [] and nonempty uses.",
            "  Transporting a type does not grant access to its members.",
        ]
    )
    return "\n".join(rows)


def contract_fix(message: str) -> str:
    """What to write in a contract file to remove the error that the core named (display only)."""
    if message.startswith("invalid JSON"):
        place = _JSON_AT.search(message)
        at = f" at line {place[1]}, column {place[2]}" if place else ""
        return f"fix the JSON syntax{at}; every key is a quoted text, and commas separate entries."
    shape = _SHAPES.match(message)
    if shape and re.search(r"requires\[\d+\]$", shape["path"]):
        return f"write {shape['what']} there, for example {_REQUIRES}."
    if shape:
        return f"write {shape['what']} at {shape['path']}; {_CONTRACT_GUIDE}."
    wrong = re.match(r"invalid type: (?P<found>.+?), expected (?P<what>.+?)(?: at line|$)", message)
    if wrong and "struct Grant" in wrong["what"]:
        return f"write a grant object there, for example {_REQUIRES}."
    if wrong:
        return f"write {wrong['what']} there instead of {wrong['found']}; {_CONTRACT_GUIDE}."
    if message.startswith("SM") and "which no node declares" in message:
        return "name the id of a component that a node declares, or add the node of that component."
    if message.startswith("SM"):
        return f"change the node so that rule {message.split()[0]} holds; {_CONTRACT_GUIDE}."
    if message.endswith("fields mismatch") or message.endswith("is missing"):
        return f"give that object only its valid fields; {_CONTRACT_GUIDE}."
    return f"correct that part of the contract; {_CONTRACT_GUIDE}."


_ESCAPE: Final = re.compile(r"_x([0-9a-f]{1,6})_")


def readable(text: str) -> str:
    """A module identity with its real characters (#1617): the collector writes a character of a
    TypeScript path segment that is no ASCII letter or digit as `_x<hex>_`. Only such an escape is
    read back; the JSON keeps the identity."""

    def back(found: re.Match[str]) -> str:
        code = int(found[1], 16)
        if code > sys.maxunicode:
            return found[0]
        char = chr(code)
        return char if char.isprintable() and not (char.isascii() and char.isalnum()) else found[0]

    return _ESCAPE.sub(back, text)


def gap_action(code: str) -> str:
    """Keep unknown action codes visible."""
    return _GAP_ACTIONS.get(code, code)


def kind_label(kind: str) -> str:
    """A gap or cause kind as words: the plain label, or the kind with spaces for dots and bars."""
    return GAP_KINDS.get(kind) or UNKNOWN_CAUSES.get(kind) or re.sub(r"[_.]+", " ", kind)


_REFUSAL_PROTOCOL: Final = "archkeel-core-refusal-1"
_PROVENANCE_PATHS: Final = re.compile(
    r"(?P<head>the core cannot read the provenance files )(?P<paths>[^:]+)(?P<tail>: each must be)"
    r"|(?P<doc_head>the provenance document )(?P<doc_path>.+?)(?P<doc_tail> is not UTF-8 text)"
)


def _unwrap_refusal_envelope(text: str) -> str:
    """Unwrap an embedded `archkeel-core-refusal-1` JSON envelope (e.g. `--system` refusals)."""
    marker = f'{{"protocol":"{_REFUSAL_PROTOCOL}"'
    decoder = json.JSONDecoder()
    while (start := text.find(marker)) != -1:
        try:
            payload, end = decoder.raw_decode(text, start)
        except json.JSONDecodeError:
            break
        if not isinstance(payload, dict) or not isinstance(payload.get("reason"), str):
            break
        subject = payload.get("subject")
        reason = payload["reason"]
        replacement = (
            f"{subject}: {reason}"
            if isinstance(subject, str) and subject and not reason.startswith(f"{subject}:")
            else reason
        )
        text = text[:start] + replacement + text[end:]
    return text


def _strip_internal_numbers(text: str) -> str:
    """Strip internal issue/AD references without erasing user-supplied provenance paths."""
    found = _PROVENANCE_PATHS.search(text)
    if found is None:
        return _NUMBERS.sub("", text)
    head = found["head"] or found["doc_head"]
    kept = found["paths"] or found["doc_path"]
    tail = found["tail"] or found["doc_tail"]
    before = _NUMBERS.sub("", text[: found.start()])
    after = _NUMBERS.sub("", text[found.end() :])
    return f"{before}{head}{kept}{tail}{after}"


def plain(text: str, typed_root: Path | None = None, resolved_root: Path | None = None) -> str:
    """A message for a user: no issue or decision number, no machine prefix, the path as typed."""
    text = _unwrap_refusal_envelope(text)
    for prefix in _PREFIXES:
        text = text.replace(prefix, "")
    for pattern, words in _OS_ERRORS:
        text = pattern.sub(words, text)
    text = _HYGIENE.sub("", _strip_internal_numbers(text)).strip()
    text = _NOT_FOUND.sub(r"imported module \1 has no file in the scan", text)
    for word, words in REASON_WORDS.items():
        text = re.sub(rf"\b{word}\b", words, text)
    if typed_root is not None and resolved_root is not None:
        text = text.replace(str(resolved_root), str(typed_root))
    return text


def file_limit(row: Mapping[str, object]) -> str:
    """Show the value, ceiling and origin exactly as published by Core."""
    if "max" not in row:
        return ""
    metric = str(row["metric"]).replace("_", " ")
    reading = f"{row['value']} {metric} · limit {row['max']} ({row['limit_scope']})"
    largest = row.get("largest_files")
    if isinstance(largest, list) and largest:
        files = ", ".join(f"{path} ({lines})" for path, lines in largest)
        return f"{reading} · largest files: {files}"
    return reading
