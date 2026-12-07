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

Outcomes (exit codes of `archkeel contract edit`):
* `applied` (0): the one file was replaced.
* `refused` (1): STRICTLY nothing was written. Classes: stale, invalid, unsafe, store.
* `could_not_run` (2): the request never reached the Core (bad input, too large, no Core binary).
* `failed_after_write` (3): a write may or did happen and the edit failed. Classes:
  unsafe_after_write, store_after_write. The files that are known are named. Read the revision
  before the next edit.
* `could_not_read_answer` (3): the request reached the Core and its answer cannot be read. A write
  may have happened: read the revision before retrying.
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
EXIT_APPLIED: Final = 0
EXIT_REFUSED: Final = 1
EXIT_COULD_NOT_RUN: Final = 2
EXIT_MAY_HAVE_WRITTEN: Final = 3
# The Core reads one request of at most 1 MiB. The edit may use half of it: the rest is envelope.
MAX_EDIT_BYTES: Final = 512 << 10
_EDIT_SCHEMA: Final = "archkeel-core-edit-1"
_MAX_RESPONSE_BYTES: Final = 64 << 20
_MARKER_6: Final = "archkeel-contract-6"


class Outcome(StrEnum):
    """What an edit came to."""

    APPLIED = "applied"
    REFUSED = "refused"
    FAILED_AFTER_WRITE = "failed_after_write"


class Refusal(StrEnum):
    """The classes of `refused`: nothing was written."""

    STALE = "stale"
    INVALID = "invalid"
    UNSAFE = "unsafe"
    STORE = "store"


class AfterWrite(StrEnum):
    """The classes of `failed_after_write`: the write may or did happen."""

    UNSAFE_AFTER_WRITE = "unsafe_after_write"
    STORE_AFTER_WRITE = "store_after_write"


class RevisionReason(StrEnum):
    """Why the revision could not be read."""

    CORE_REFUSED_THE_CONTRACT = "core_refused_the_contract"
    NOT_MARKER_6 = "not_marker_6"
    NO_DOCUMENT_REVISION = "no_document_revision"


class RevisionUnavailable(CoreError):
    """The revision could not be read, for a typed reason. Nothing was written."""

    def __init__(self, reason: RevisionReason, detail: str) -> None:
        super().__init__(f"{reason.value}: {detail}")
        self.reason = reason


class EditTooLarge(CoreError):
    """The edit is over the bound; it was not sent."""


class AnswerUnreadable(CoreError):
    """The request reached the Core and its answer cannot be read: a write may have happened."""

    def __init__(self, detail: str) -> None:
        super().__init__(
            f"could_not_read_answer: {detail}; a write may have happened: "
            "read the revision before retrying"
        )


@dataclass(frozen=True)
class EditResult:
    """The answer of the Core to one edit. The writer authorizes nothing: `authorized` is false."""

    outcome: Outcome
    kind: Refusal | AfterWrite | None
    revision: str | None
    files: tuple[str, ...]
    message: str | None

    @property
    def applied(self) -> bool:
        """True when the file was replaced."""
        return self.outcome is Outcome.APPLIED

    def exit_code(self) -> int:
        """The exit code of the command for this result."""
        return {
            Outcome.APPLIED: EXIT_APPLIED,
            Outcome.REFUSED: EXIT_REFUSED,
            Outcome.FAILED_AFTER_WRITE: EXIT_MAY_HAVE_WRITTEN,
        }[self.outcome]

    def as_json(self) -> dict[str, object]:
        """The result as the command line and MCP show it."""
        return {
            "outcome": self.outcome.value,
            "kind": self.kind.value if self.kind else None,
            "revision": self.revision,
            "files": list(self.files),
            "message": self.message,
            "authorized": False,
            "authorization": AUTHORIZATION,
        }


def _ask(root: Path, binary: Path, request: dict[str, object]) -> bytes:
    """Run one request. A failure from here on happened after the Core could have acted."""
    confirm(binary)
    envelope = {"protocol": SCAN_PROTOCOL, "root": str(root), "config": "archkeel.toml"}
    payload = json.dumps(envelope | request)
    raw, status = exchange(
        str(binary), "scan", payload.encode(), max_output_bytes=_MAX_RESPONSE_BYTES
    )
    if status != 0:
        raise CoreError(f"the Core request ended with exit {status}")
    return raw


def read_revision(root: Path, binary: Path) -> str:
    """The revision of the marker-6 document: the value that the next edit must carry."""
    raw = _ask(root, binary, {"mode": "contract_v2"})
    try:
        document = as_object(json.loads(raw, object_pairs_hook=unique_fields), "contract")
        outcome = as_text(document["outcome"], "outcome")
        schema = document.get("contract_schema")
        revision = document.get("document_revision")
        issues = document.get("issues")
        if outcome != "completed":
            detail = json.dumps(issues)[:300]
            raise RevisionUnavailable(RevisionReason.CORE_REFUSED_THE_CONTRACT, detail)
        if schema != _MARKER_6:
            raise RevisionUnavailable(RevisionReason.NOT_MARKER_6, f"contract_schema is {schema!r}")
        if revision is None:
            raise RevisionUnavailable(RevisionReason.NO_DOCUMENT_REVISION, "the Core gave none")
        return as_text(revision, "document_revision")
    except RevisionUnavailable:
        raise
    except (ValueError, KeyError, TypeError, RecursionError, CoreError) as error:
        raise CoreError(
            f"the Core answer to the contract read cannot be read: {error!r}"
        ) from error


def parse_answer(raw: bytes) -> EditResult:
    """The one strict reader of the answer. Any malformed answer is `AnswerUnreadable`."""
    try:
        answer = as_object(json.loads(raw, object_pairs_hook=unique_fields), "edit result")
        if as_text(answer["schema_version"], "schema_version") != _EDIT_SCHEMA:
            raise CoreError("another version of the edit answer")
        if extra := sorted(
            set(answer) - {"schema_version", "outcome", "kind", "revision", "files", "message"}
        ):
            raise CoreError(f"unknown fields: {', '.join(extra)}")
        outcome = Outcome(as_text(answer["outcome"], "outcome"))
        files = as_text_list(answer.get("files", []), "files")
        message = as_text(answer["message"], "message") if "message" in answer else None
        revision = as_text(answer["revision"], "revision") if "revision" in answer else None
        if outcome is Outcome.APPLIED:
            if revision is None or answer.get("kind") is not None or len(files) != 1:
                raise CoreError("an applied edit names one file and a revision, and no class")
            return EditResult(outcome, None, revision, files, None)
        text = as_text(answer["kind"], "kind")
        if outcome is Outcome.REFUSED:
            return EditResult(outcome, Refusal(text), revision, files, message)
        if revision is not None:
            raise CoreError("a failed write has no revision")
        return EditResult(outcome, AfterWrite(text), None, files, message)
    except (ValueError, KeyError, TypeError, RecursionError, CoreError) as error:
        raise AnswerUnreadable(repr(error)) from error


def apply_edit(
    root: Path, binary: Path, expected_revision: str, edit: dict[str, object]
) -> EditResult:
    """Send one typed edit. The Core decides; this reads its answer strictly."""
    encoded = json.dumps(edit)
    if len(encoded.encode()) > MAX_EDIT_BYTES:
        raise EditTooLarge(f"the edit is over {MAX_EDIT_BYTES} bytes; it was not sent")
    try:
        raw = _ask(
            root,
            binary,
            {"mode": "contract_edit", "expected_revision": expected_revision, "edit": edit},
        )
    except CoreError as error:
        raise AnswerUnreadable(str(error)) from error
    return parse_answer(raw)


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="archkeel contract",
        description=f"Edit the marker-6 contract through the Core. An edit {AUTHORIZATION}.",
        epilog=(
            "exit codes of edit: 0 applied; 1 refused (strictly nothing was written: stale, "
            "invalid, unsafe, store); 2 could not run (nothing was sent); 3 a write may or did "
            "happen (failed_after_write, or could_not_read_answer): read the revision before "
            "the next edit"
        ),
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


def _read_edit(options: argparse.Namespace) -> dict[str, object]:
    if options.edit is not None:
        text = options.edit
    else:
        with options.edit_file.open("rb") as handle:
            data = handle.read(MAX_EDIT_BYTES + 1)
        if len(data) > MAX_EDIT_BYTES:
            raise EditTooLarge(f"the edit file is over {MAX_EDIT_BYTES} bytes; it was not sent")
        text = data.decode("utf-8")
    return as_object(json.loads(text, object_pairs_hook=unique_fields), "edit")


def run(argv: Sequence[str]) -> int:
    """Run `archkeel contract ...`; the exit codes are in the module text."""
    options = _parser().parse_args(list(argv))
    root = options.root.resolve()
    try:
        binary = locate_core()
        if options.action == "revision":
            print(json.dumps({"revision": read_revision(root, binary)}))
            return EXIT_APPLIED
        edit = _read_edit(options)
        result = apply_edit(root, binary, options.expected_revision, edit)
    except AnswerUnreadable as error:
        print(
            json.dumps(
                {"outcome": "could_not_read_answer", "message": str(error), "authorized": False}
            )
        )
        return EXIT_MAY_HAVE_WRITTEN
    except (CoreError, OSError, ValueError, RecursionError) as error:
        print(json.dumps({"outcome": "could_not_run", "message": str(error), "authorized": False}))
        return EXIT_COULD_NOT_RUN
    print(json.dumps(result.as_json()))
    return result.exit_code()


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
