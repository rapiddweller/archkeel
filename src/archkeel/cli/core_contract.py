# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Edit the marker-6 contract through the Core: `archkeel contract revision` and `... edit`.

The shell holds no grammar and no edit logic. It sends the typed `edit` and the
`expected_revision` that the caller read to the Core request `contract_edit` (the one Contract
Writer, AD-3405), and it prints the answer of the Core. Studio, the command line and MCP use this
one request.

An edit writes DRAFT INTENT into the working tree. It authorizes nothing: authorization is the
protected Git review of the revision. The answer always says `"authorized": false`.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path
from typing import Final

from .core_binary import confirm, locate_core
from .core_json import CoreError, as_object, as_text, as_text_list, unique_fields
from .native_scan import SCAN_PROTOCOL, exchange

AUTHORIZATION: Final = (
    "writes DRAFT intent; authorization is the protected Git review of the revision"
)
_EDIT_SCHEMA: Final = "archkeel-core-edit-1"
_MAX_RESPONSE_BYTES: Final = 64 << 20


class Refusal(StrEnum):
    """The named classes of a refused edit, as the Core words them."""

    STALE = "stale"
    INVALID = "invalid"
    UNSAFE = "unsafe"
    STORE = "store"
    UNSAFE_AFTER_WRITE = "unsafe_after_write"


@dataclass(frozen=True)
class EditResult:
    """The answer of the Core to one edit. The writer authorizes nothing: `authorized` is false."""

    applied: bool
    refusal: Refusal | None
    revision: str | None
    files: tuple[str, ...]
    message: str | None
    authorized: bool = False

    def as_json(self) -> dict[str, object]:
        """The result as the command line and MCP show it."""
        return {
            "outcome": "applied" if self.applied else "refused",
            "refusal": self.refusal.value if self.refusal else None,
            "revision": self.revision,
            "files": list(self.files),
            "message": self.message,
            "authorized": False,
            "authorization": AUTHORIZATION,
        }


def _ask(root: Path, binary: Path, request: dict[str, object]) -> object:
    confirm(binary)
    payload = json.dumps(
        {"protocol": SCAN_PROTOCOL, "root": str(root), "config": "archkeel.toml"} | request
    )
    raw, status = exchange(
        str(binary), "scan", payload.encode(), max_output_bytes=_MAX_RESPONSE_BYTES
    )
    if status != 0:
        raise CoreError(f"the Core contract request failed with exit {status}")
    try:
        return json.loads(raw, object_pairs_hook=unique_fields)
    except ValueError as error:
        raise CoreError("the Core gave an answer that is not JSON") from error


def read_revision(root: Path, binary: Path) -> str:
    """The revision of the marker-6 document: the value that the next edit must carry."""
    document = as_object(_ask(root, binary, {"mode": "contract_v2"}), "contract")
    if as_text(document["outcome"], "outcome") != "completed":
        raise CoreError("the Core could not read the contract tree")
    revision = document.get("document_revision")
    if revision is None:
        raise CoreError("the contract is not a marker-6 contract: it has no document revision")
    return as_text(revision, "document_revision")


def apply_edit(
    root: Path, binary: Path, expected_revision: str, edit: dict[str, object]
) -> EditResult:
    """Send one typed edit. The Core decides; this reads its answer strictly."""
    answer = as_object(
        _ask(
            root,
            binary,
            {"mode": "contract_edit", "expected_revision": expected_revision, "edit": edit},
        ),
        "edit result",
    )
    if as_text(answer["schema_version"], "schema_version") != _EDIT_SCHEMA:
        raise CoreError("the Core gave an edit answer of another version")
    allowed = {"schema_version", "outcome", "kind", "revision", "files", "message"}
    if extra := sorted(set(answer) - allowed):
        raise CoreError(f"the Core edit answer has unknown fields: {', '.join(extra)}")
    outcome = as_text(answer["outcome"], "outcome")
    files = as_text_list(answer.get("files", []), "files")
    message = as_text(answer["message"], "message") if "message" in answer else None
    revision = as_text(answer["revision"], "revision") if "revision" in answer else None
    if outcome == "applied":
        if revision is None:
            raise CoreError("the Core applied an edit without a revision")
        return EditResult(True, None, revision, files, None)
    if outcome != "refused":
        raise CoreError(f"the Core gave the edit outcome {outcome!r}")
    try:
        kind = Refusal(as_text(answer["kind"], "kind"))
    except ValueError as error:
        raise CoreError("the Core gave an edit refusal of an unknown class") from error
    return EditResult(False, kind, revision, files, message)


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="archkeel contract",
        description=f"Edit the marker-6 contract through the Core. An edit {AUTHORIZATION}.",
    )
    sub = parser.add_subparsers(dest="action", required=True)
    for name, text in (
        ("revision", "Print the revision that the next edit must carry."),
        ("edit", f"Send one typed edit. It {AUTHORIZATION}."),
    ):
        action = sub.add_parser(name, help=text, description=text)
        action.add_argument("--root", type=Path, default=Path.cwd())
    edit = sub.choices["edit"]
    edit.add_argument("--expected-revision", required=True)
    source = edit.add_mutually_exclusive_group(required=True)
    source.add_argument("--edit", help="the typed edit as JSON")
    source.add_argument("--edit-file", type=Path, help="a file that holds the typed edit")
    return parser


def run(argv: Sequence[str]) -> int:
    """Run `archkeel contract ...`. Exit 0: applied or revision printed; 1: refused; 2: error."""
    options = _parser().parse_args(list(argv))
    root = options.root.resolve()
    try:
        binary = locate_core()
        if options.action == "revision":
            print(json.dumps({"revision": read_revision(root, binary)}))
            return 0
        text = options.edit if options.edit is not None else options.edit_file.read_text("utf-8")
        edit = as_object(json.loads(text, object_pairs_hook=unique_fields), "edit")
        result = apply_edit(root, binary, options.expected_revision, edit)
    except (CoreError, OSError, ValueError) as error:
        print(json.dumps({"outcome": "error", "message": str(error), "authorized": False}))
        return 2
    print(json.dumps(result.as_json()))
    return 0 if result.applied else 1


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
