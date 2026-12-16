# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Edit the marker-6 contract through the Core: `archkeel contract revision` and `... edit`.

The shell describes request fields for clients. Only Core validates and applies edits.
The shell sends the typed `edit` and the
`expected_revision` that the caller read to the Core request `contract_edit` (the one Contract
Writer, AD-3405), and it shows the answer of the Core. Studio, the command line and MCP use this
one request. A new Contract starts with the edit `init_contract` and the revision `none`; the scan
configuration (`archkeel.toml`) is not part of the Contract and this command never writes it.

An edit writes DRAFT INTENT into the working tree. It authorizes nothing: authorization is the
protected Git review of the revision. The answer always says `"authorized": false`.

OUTCOMES (one definition: the Core enum; the exit code of `archkeel contract edit` follows):

* `applied` (0): the edit succeeded; one file was replaced.
* `refused` (1): no Contract content changed. The `cause` says why.
* `could_not_run` (2): the request was not executed (bad input, an edit over the bound, no Core
  binary, a request that is not an edit).
* `failed_after_write` (3): a write may or did happen. Read the current revision before retrying.
* `unknown_outcome` (3): the answer was lost or cannot be trusted. Read the current revision
  before retrying.

CAUSES are a separate field: stale, invalid, unsafe, store, exists.
"""

from __future__ import annotations

import json
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from enum import StrEnum
from functools import cache
from pathlib import Path
from typing import Final

from .core_arguments import ContractOptions, parse_contract
from .core_binary import confirm, locate_core
from .core_edit_schema import edit_operations
from .core_help import IDENTIFIER_FORMATS, contract_operations
from .core_json import CoreError, as_object, as_text, as_text_list, unique_fields
from .core_schema import contract_definitions, schema_file
from .native_scan import SCAN_PROTOCOL, exchange

AUTHORIZATION: Final = (
    "writes DRAFT intent; authorization is the protected Git review of the revision"
)
OUTCOME_TABLE: Final = (
    "outcomes and exit codes: applied 0; refused 1 (no Contract content changed); "
    "could_not_run 2 (the request was not executed); failed_after_write 3 and unknown_outcome 3 "
    "(a write may or did happen, or the answer is lost: read the current revision before retrying)"
)
# The revision of a repository that holds no Contract: what `init_contract` expects.
INITIAL_REVISION: Final = "none"
# The Core reads one request of at most 1 MiB. The edit may use half of it: the rest is envelope.
MAX_EDIT_BYTES: Final = 524_288
EDIT_SCHEMA: Final = "archkeel-core-edit-2"
_MAX_RESPONSE_BYTES: Final = 64 << 20


@dataclass(frozen=True)
class Outcome:
    """One outcome of an edit. The Core enum defines it; this is a row of the generated file
    `schema/archkeel-edit-outcomes-1.json`, never a second table."""

    value: str
    exit_code: int
    caller_side: bool
    core_sends: bool
    read_revision_before_retry: bool


def _load_outcomes() -> dict[str, Outcome]:
    path = schema_file("archkeel-edit-outcomes-1.json")
    try:
        rows = json.loads(path.read_text(encoding="utf-8"))["outcomes"]
        return {row["name"]: Outcome(**{"value": row.pop("name"), **row}) for row in rows}
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise CoreError(f"the outcome definition cannot be read: {error!r}") from error


OUTCOMES: Final = _load_outcomes()
APPLIED: Final = OUTCOMES["applied"]
REFUSED: Final = OUTCOMES["refused"]
COULD_NOT_RUN: Final = OUTCOMES["could_not_run"]
FAILED_AFTER_WRITE: Final = OUTCOMES["failed_after_write"]
UNKNOWN_OUTCOME: Final = OUTCOMES["unknown_outcome"]


class Cause(StrEnum):
    """Why an edit did not apply: separate from the outcome."""

    STALE = "stale"
    INVALID = "invalid"
    UNSAFE = "unsafe"
    STORE = "store"
    EXISTS = "exists"


@cache
def contract_edit_schema_summary() -> dict[str, object]:
    """Describe the Writer request format and the Core outcome contract."""
    defs = contract_definitions()
    return {
        "schema_version": EDIT_SCHEMA,
        "contract_schema": as_text_list(defs["Marker"]["enum"], "Marker")[0],
        "initial_revision": INITIAL_REVISION,
        "max_edit_bytes": MAX_EDIT_BYTES,
        "authorization": AUTHORIZATION,
        "outcomes": {
            name: {
                "exit_code": row.exit_code,
                "caller_side": row.caller_side,
                "core_sends": row.core_sends,
                "read_revision_before_retry": row.read_revision_before_retry,
            }
            for name, row in OUTCOMES.items()
        },
        "causes": [cause.value for cause in Cause],
        "operations": edit_operations(INITIAL_REVISION),
        "identifier_formats": IDENTIFIER_FORMATS,
        "identifier_patterns": {
            name: defs[name]["pattern"] for name in ("ItemBinding", "OperationRef", "Slug", "Name")
        },
        "decided_by_values": defs["DecidedBy"]["enum"],
        "lifecycle_values": defs["Lifecycle"]["enum"],
    }


class RevisionReason(StrEnum):
    """Why the revision could not be read."""

    CORE_REFUSED_THE_CONTRACT = "core_refused_the_contract"
    NO_DOCUMENT_REVISION = "no_document_revision"


class RevisionUnavailable(CoreError):
    """The revision could not be read, for a typed reason. Nothing was written."""

    def __init__(
        self,
        reason: RevisionReason,
        detail: str,
        *,
        issues: Sequence[object] = (),
    ) -> None:
        # Store typed fields on Exception.args so this error stays immutable without writes.
        Exception.__init__(self, f"{reason.value}: {detail}", reason, tuple(issues))

    def __str__(self) -> str:
        return str(self.args[0]) if self.args else ""

    @property
    def reason(self) -> RevisionReason:
        """The typed reason why the revision could not be read."""
        if len(self.args) > 1 and isinstance(self.args[1], RevisionReason):
            return self.args[1]
        return RevisionReason.CORE_REFUSED_THE_CONTRACT

    @property
    def issues(self) -> list[object]:
        """The structured contract issues reported by the Core, when present."""
        if len(self.args) > 2 and isinstance(self.args[2], tuple):
            return list(self.args[2])
        return []


class EditTooLarge(CoreError):
    """The edit is over the bound; it was not sent."""


class AnswerUnreadable(CoreError):
    """The request reached the Core and its answer cannot be read."""


@dataclass(frozen=True)
class EditResult:
    """The answer to one edit. The writer authorizes nothing: `authorized` is false."""

    outcome: Outcome
    cause: Cause | None
    revision: str | None
    files: tuple[str, ...]
    message: str | None

    @property
    def applied(self) -> bool:
        """True when the file was replaced."""
        return self.outcome is APPLIED

    def exit_code(self) -> int:
        """The exit code of the command for this result."""
        return self.outcome.exit_code

    def as_json(self) -> dict[str, object]:
        """The result as the command line and MCP show it."""
        return {
            "outcome": self.outcome.value,
            "cause": self.cause.value if self.cause else None,
            "revision": self.revision,
            "files": list(self.files),
            "message": self.message,
            "exit_code": self.exit_code(),
            "read_revision_before_retry": self.outcome.read_revision_before_retry,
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


def _architecture_revision(document: dict[str, object]) -> str | None:
    revision = document.get("revision")
    digest = revision.get("digest") if isinstance(revision, dict) else None
    return digest if isinstance(digest, str) else None


def read_tree(root: Path, binary: Path) -> dict[str, object]:
    """The marker-6 Contract as the Core reads it: the revision that the next edit must carry,
    and the node documents as they are written (`documents`, by repository-relative file)."""
    raw = _ask(root, binary, {"mode": "contract_v2"})
    try:
        document = as_object(json.loads(raw, object_pairs_hook=unique_fields), "contract")
        if as_text(document["outcome"], "outcome") != "completed":
            raw_issues = document.get("issues")
            issues = raw_issues if isinstance(raw_issues, list) else []
            raw_detail = json.dumps(raw_issues)
            detail = (
                raw_detail
                if len(raw_detail) <= 300
                else f"{raw_detail[:300]}... ({len(raw_detail)} chars total; {len(issues)} issues)"
            )
            raise RevisionUnavailable(
                RevisionReason.CORE_REFUSED_THE_CONTRACT, detail, issues=issues
            )
        revision = document.get("document_revision")
        if isinstance(revision, str):
            return {
                "revision": revision,
                "documents": document.get("documents"),
                "issues": document.get("issues"),
                # The tree revision without the layout part, as the Core publishes it. Read only.
                "architecture_revision": _architecture_revision(document),
            }
        generation = document.get("contract_schema")
        cause = document.get("document_revision_error")
        raise RevisionUnavailable(
            RevisionReason.NO_DOCUMENT_REVISION,
            f"the Core names the contract generation {generation!r} and gives no revision"
            + (f" ({cause})" if isinstance(cause, str) else ""),
        )
    except RevisionUnavailable:
        raise
    except (ValueError, KeyError, TypeError, RecursionError, CoreError) as error:
        raise CoreError(
            f"the Core answer to the contract read cannot be read: {error!r}"
        ) from error


def _read_revision(root: Path, binary: Path) -> str:
    """The revision of the marker-6 document: the value that the next edit must carry."""
    return str(read_tree(root, binary)["revision"])


def parse_answer(raw: bytes) -> EditResult:
    """The one strict reader of the answer. Any malformed answer is `AnswerUnreadable`."""
    try:
        answer = as_object(json.loads(raw, object_pairs_hook=unique_fields), "edit result")
        if as_text(answer["schema_version"], "schema_version") != EDIT_SCHEMA:
            raise CoreError("another version of the edit answer")
        allowed = {
            "schema_version",
            "outcome",
            "exit_code",
            "cause",
            "revision",
            "files",
            "message",
        }
        if extra := sorted(set(answer) - allowed):
            raise CoreError(f"unknown fields: {', '.join(extra)}")
        name = as_text(answer["outcome"], "outcome")
        if name not in OUTCOMES or not OUTCOMES[name].core_sends:
            raise CoreError(f"the Core never sends the outcome {name!r}")
        outcome = OUTCOMES[name]
        code = answer.get("exit_code")
        # `type` is exact on purpose: in JSON-as-Python `True == 1` and `1.0 == 1`.
        if type(code) is not int or code != outcome.exit_code:
            raise CoreError("the exit class of the answer differs from the definition")
        files = as_text_list(answer["files"], "files")
        cause = Cause(as_text(answer["cause"], "cause")) if "cause" in answer else None
        message = as_text(answer["message"], "message") if "message" in answer else None
        revision = as_text(answer["revision"], "revision") if "revision" in answer else None
        _check_shape(outcome, cause, revision, files)
        return EditResult(outcome, cause, revision, files, message)
    except (ValueError, KeyError, TypeError, RecursionError, CoreError) as error:
        raise AnswerUnreadable(repr(error)) from error


def _check_shape(
    outcome: Outcome, cause: Cause | None, revision: str | None, files: tuple[str, ...]
) -> None:
    """Each outcome has one shape. A mixed answer cannot be trusted."""
    if outcome is APPLIED:
        ok = cause is None and revision is not None and len(files) == 1
    elif outcome is REFUSED:
        ok = (
            cause is not None and not files
        )  # a refusal that names a file is malformed: a write happened
    elif outcome is COULD_NOT_RUN:
        ok = cause is not None and not files and revision is None
    elif outcome is FAILED_AFTER_WRITE:
        ok = cause in (Cause.UNSAFE, Cause.STORE) and len(files) == 1 and revision is None
    else:
        ok = False  # the Core never sends unknown_outcome
    if not ok:
        raise CoreError(f"the answer does not have the shape of {outcome.value}")


def could_not_run(message: str) -> EditResult:
    """The shell could not send the request to the Writer."""
    return EditResult(COULD_NOT_RUN, None, None, (), message)


def run_edit(
    root: Path, binary: Path, expected_revision: str, edit: dict[str, object]
) -> EditResult:
    """Send one typed edit and ALWAYS return the typed answer, for the command line and for MCP."""
    try:
        return apply_edit(root, binary, expected_revision, edit)
    except AnswerUnreadable as error:
        text = f"{error}; a write may have happened: read the current revision before retrying"
    except (CoreError, OSError, ValueError, RecursionError) as error:
        return could_not_run(str(error))
    except Exception as error:  # noqa: BLE001 - the request may have reached the Core: never claim less
        text = f"{error!r}; a write may have happened: read the current revision before retrying"
    return EditResult(UNKNOWN_OUTCOME, None, None, (), text)


def apply_edit(
    root: Path, binary: Path, expected_revision: str, edit: dict[str, object]
) -> EditResult:
    """Send one typed edit. Raises `EditTooLarge` before sending, `AnswerUnreadable` after."""
    if len(json.dumps(edit).encode()) > MAX_EDIT_BYTES:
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


def _read_edit(options: ContractOptions) -> dict[str, object]:
    if options.edit is not None:
        text = options.edit
    elif options.edit_file is not None:
        with options.edit_file.open("rb") as handle:
            data = handle.read(MAX_EDIT_BYTES + 1)
        if len(data) > MAX_EDIT_BYTES:
            raise EditTooLarge(f"the edit file is over {MAX_EDIT_BYTES} bytes; it was not sent")
        text = data.decode("utf-8")
    else:
        raise CoreError("an edit requires --edit or --edit-file")
    return as_object(json.loads(text, object_pairs_hook=unique_fields), "edit")


def run(argv: Sequence[str]) -> int:
    """Run `archkeel contract ...`; the exit codes are in the module text."""
    options = parse_contract(
        argv,
        authorization=AUTHORIZATION,
        outcome_table=OUTCOME_TABLE,
        operations=contract_operations(INITIAL_REVISION),
    )
    root = options.root.resolve()
    try:
        binary = locate_core()
        if options.action == "revision":
            print(json.dumps({"revision": _read_revision(root, binary)}))
            return 0
        result = run_edit(root, binary, options.expected_revision, _read_edit(options))
    except (CoreError, OSError, ValueError, RecursionError) as error:
        result = could_not_run(str(error))
    print(json.dumps(result.as_json()))
    return result.exit_code()


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
