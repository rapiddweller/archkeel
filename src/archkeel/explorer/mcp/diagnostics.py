# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Session diagnostics and Core-derived edit schema guidance for MCP."""

from __future__ import annotations

import hashlib
import platform
import shlex
import sys
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Final

from ...exchange.core_binary import (
    INSTALL_COMMAND,
    installed_version,
    locate_core,
    pip_install_command,
)
from ...exchange.core_contract import contract_edit_schema_summary
from ...exchange.core_json import CoreError
from ..publish.store_timings import scan_timings
from ..query.dispatch import query
from ..records.locations import Row
from ..records.rows import ArtifactKind
from ..snapshot.core_explorer_identity import FingerprintResult, unpack_fingerprint
from .session import (
    _contract_revision_call,
    _freshness_reason,
    _Mode,
    _Session,
    _session_of,
    _snapshot_metadata,
)


def _tax(code: str, summary: str, symptoms: str, detection: str, recovery: str) -> dict[str, str]:
    return {
        "code": code,
        "summary": summary,
        "symptoms": symptoms,
        "detection": detection,
        "recovery": recovery,
    }


_CODE_TOOLS = frozenset({"code_search", "code_source", "call_paths", "change_impact"})


def missing_transport(error: ImportError) -> str:
    """Say why the MCP transport cannot load, and what the user can do."""
    # The same condition as the marker of the dependency in pyproject.toml.
    if (sys.platform, platform.machine()) == ("darwin", "x86_64"):
        # Rosetta changes the machine name, but not the version text of the kernel.
        if "ARM64" in platform.version():
            return (
                "MCP is not available with this Python: it is for Intel, and this Mac has Apple "
                "Silicon. Install a Python for arm64, then install ArchKeel with it. "
                "The CLI and Studio also work with this Python."
            )
        return (
            "MCP is not available on an Intel Mac: the package `cryptography` has no secure "
            "version with a wheel for it. The CLI and Studio work."
        )
    # fastmcp hides a missing nested package behind its own install hint.
    return (
        f"The ArchKeel installation is not complete: {error.__cause__ or error}. "
        f"Install it again: {pip_install_command(shlex.quote(sys.executable))}"
    )


_TAXONOMY_ENTRIES: Final[tuple[dict[str, str], ...]] = (
    _tax(
        "missing_registration",
        "No ArchKeel MCP server is registered in the coding-agent client configuration.",
        "Agent sees no archkeel MCP tools in a fresh session; only SKILL.md is present.",
        "Host-side config check (`codex mcp list`, `.mcp.json`); skill install skips MCP.",
        (
            "Register `archkeel mcp --root <repo>` (`codex mcp add archkeel -- "
            "/abs/path/to/archkeel mcp --root /abs/path/to/repo`) and reload."
        ),
    ),
    _tax(
        "configured_server_not_loaded",
        "MCP server is configured on disk, but the active client session has not loaded it.",
        (
            "`codex mcp list` or `.mcp.json` shows `archkeel`, yet session lacks "
            "`overview`, `contract_read`, or `session_info`."
        ),
        "Compare disk config against session tools; server cannot inspect client memory.",
        "Start a fresh client session or reload MCP servers so the client spawns `archkeel mcp`.",
    ),
    _tax(
        "connection_failure",
        "Client failed to start `archkeel mcp` or the stdio handshake exited.",
        "Client reports startup error/broken pipe, or `archkeel mcp` exits 2 before serving tools.",
        (
            "Run `archkeel mcp --root <repo>` in a shell to read stderr "
            "(`CoreBinaryNotFound`, `TargetRefused`, invalid config)."
        ),
        (
            f"Fix the pinned binary path, install the prebuilt wheel with `{INSTALL_COMMAND}` "
            "(in a source checkout: `make core`), and point `--root` at a committed Git repo."
        ),
    ),
    _tax(
        "wrong_worktree",
        "Connected MCP server is bound to a different repository or Git worktree than the agent.",
        "`session_info` `bound_worktree` differs from the working directory being edited.",
        "Call `session_info(expected_root='<dir>')` and inspect `worktree_match`.",
        (
            "Update the MCP registration `--root` to the intended worktree path and "
            "reload the client session."
        ),
    ),
    _tax(
        "unsupported_capability",
        "Requested tool or mode operation is unsupported in the active `session_mode`.",
        (
            "`verdict`/`findings` return `not_available` in `target` mode, or `rescan()` "
            "refuses in `pinned_snapshot`."
        ),
        (
            "Call `session_info()` and inspect `session_mode`, "
            "`fresh_measurement_supported`, and `capabilities`."
        ),
        (
            "Restart `archkeel mcp` with `--root <repo>` (and `--system` for multi-part "
            "trees) for live verification."
        ),
    ),
    _tax(
        "rejected_input",
        "Server or Core Writer deterministically refused an edit or query argument.",
        (
            "`contract_edit` returns `refused` (`stale|invalid|unsafe|store|exists`) "
            "or `could_not_run`."
        ),
        (
            "Inspect `outcome`, `cause`, `message`, and `read_revision_before_retry` "
            "in the tool reply."
        ),
        (
            "Call `contract_revision()` before retrying `stale` / "
            "`read_revision_before_retry=true`; check `contract_edit_schema`."
        ),
    ),
)

_TAXONOMY_BY_CODE: Final[dict[str, dict[str, str]]] = {
    entry["code"]: entry for entry in _TAXONOMY_ENTRIES
}


def diagnostic_taxonomy() -> list[Row]:
    """Return the structured MCP failure taxonomy shared across diagnostics and docs."""
    return [dict(entry) for entry in _TAXONOMY_ENTRIES]


def diagnostic_entry(code: str, *, detail: str | None = None) -> Row:
    """Build one structured diagnostic entry from the canonical taxonomy."""
    base = _TAXONOMY_BY_CODE.get(code)
    if base is None:
        raise ValueError(f"unknown diagnostic taxonomy code: {code!r}")
    entry: Row = dict(base)
    if detail is not None:
        entry["detail"] = detail
    return entry


def _sha256_of(binary: Path) -> str | None:
    try:
        with binary.open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest()
    except OSError:
        return None


def _binary_kind(binary: Path) -> str:
    if binary.parent.name == "_native":
        return "bundled"
    if binary.parent.name == "release" and binary.parent.parent.name == "target":
        return "checkout_release"
    if binary.parent.name == "debug" and binary.parent.parent.name == "target":
        return "checkout_debug"
    return "custom"


def _core_identity(core_binary_path: Path | None = None) -> Row:
    try:
        binary = core_binary_path if core_binary_path is not None else locate_core()
    except (CoreError, OSError) as error:
        return {
            "available": False,
            "path": None,
            "kind": None,
            "version": installed_version(),
            "sha256": None,
            "error": str(error),
        }
    return {
        "available": True,
        "path": str(binary),
        "kind": _binary_kind(binary),
        "version": installed_version(),
        "sha256": _sha256_of(binary),
        "error": None,
    }


def session_diagnostics(
    source: Path | _Session | None,
    root: Path,
    *,
    fingerprint: Callable[[], FingerprintResult] | None = None,
    registered_tools: Sequence[str] = (),
    expected_root: str = "",
    core_binary_path: Path | None = None,
    system: bool = False,
    code_index: Mapping[str, object] | None = None,
) -> Row:
    """Collect authoritative MCP session identity, capabilities, schema, and diagnostics."""
    resolved_root = root.resolve()
    worktree_match: bool | None = None
    worktree_diagnostic: Row | None = None
    if expected_root:
        candidate = Path(expected_root).expanduser().resolve()
        worktree_match = candidate == resolved_root
        if not worktree_match:
            worktree_diagnostic = diagnostic_entry(
                "wrong_worktree",
                detail=f"Session bound_worktree is {resolved_root}, expected {candidate}.",
            )

    common: Row = {
        "server_version": installed_version(),
        "bound_worktree": str(resolved_root),
        "worktree_match": worktree_match,
        "worktree_diagnostic": worktree_diagnostic,
        "available_tools": list(registered_tools),
        "diagnostic_taxonomy": diagnostic_taxonomy(),
        "scan_timings": scan_timings(resolved_root),
        "code_index": code_index,
    }
    active = _session_of(source) if source is not None else None
    unavailable = active.unavailable() if active is not None else None
    if active is None or unavailable:
        return (
            common
            | (unavailable or {})
            | {
                "session_mode": active.mode if active is not None else "code",
                "snapshot_id": None,
                "native_core": _core_identity(core_binary_path),
                "fresh_measurement_supported": False,
                "capabilities": {
                    "code_analysis": active is None and _CODE_TOOLS.issubset(registered_tools),
                    "system_scope": system,
                    "verification_queries": False,
                    "fresh_verification_rescan": False,
                    "contract_read": False,
                    "contract_edit": False,
                },
            }
        )
    snapshot_path = active.current().path
    snapshot_kind, identity = _snapshot_metadata(snapshot_path, resolved_root)
    session_mode = active.mode
    rescan = active.has_rescan_recipe()
    fresh_supported, fresh_reason = _freshness_reason(session_mode, rescan)
    verdict_freshness: object = None
    if snapshot_kind is ArtifactKind.TARGET:
        verdict_kind: object = snapshot_kind
    else:
        current, digests = unpack_fingerprint(fingerprint)
        v_row = query(snapshot_path, resolved_root, "verdict", {}, current=current, digests=digests)
        verdict_freshness, verdict_kind = v_row.get("freshness"), v_row.get("kind")

    core_info = _core_identity(core_binary_path or active.binary)
    live_rev_row = _contract_revision_call(resolved_root)
    live_revision = live_rev_row.get("revision")

    core_ok = bool(core_info["available"])
    return common | {
        "native_core": core_info,
        "config": active.config,
        "session_mode": session_mode,
        "scan_state": "ready",
        "snapshot_kind": snapshot_kind,
        "fresh_measurement_supported": fresh_supported,
        "fresh_measurement_reason": fresh_reason,
        "snapshot_id": snapshot_path.stem,
        "no_verdict_reason": active.reasons.get(snapshot_path),
        "source_commit": identity.get("git_head"),
        "live_contract_revision": live_revision,
        "live_architecture_revision": live_rev_row.get("architecture_revision"),
        "live_contract_error": live_rev_row.get("message") if live_revision is None else None,
        "evaluated_contract_revision": identity.get("contract_revision"),
        "verdict_freshness": verdict_freshness,
        "verdict_kind": verdict_kind,
        "capabilities": {
            "code_analysis": _CODE_TOOLS.issubset(registered_tools),
            "contract_read": core_ok,
            "contract_edit": core_ok and "contract_edit" in registered_tools,
            "contract_edit_authorizes": False,
            "target_projection_rescan": session_mode == _Mode.TARGET and rescan,
            "fresh_verification_rescan": fresh_supported,
            "verification_queries": snapshot_kind is ArtifactKind.VERIFICATION,
            "system_scope": session_mode == _Mode.LIVE_SYSTEM,
            "story_playback": "story_read" in registered_tools,
            "story_save": "story_save" in registered_tools,
        },
        "contract_edit_schema": contract_edit_schema_summary(),
    }
