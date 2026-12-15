# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Session diagnostics, host setup checks, and Core-derived edit schema guidance for MCP."""

from __future__ import annotations

import hashlib
import json
import shutil
import sys
from collections.abc import Callable, Sequence
from functools import cache
from pathlib import Path
from typing import Final

from .cli.core_binary import installed_version, locate_core
from .cli.core_contract import (
    AUTHORIZATION,
    EDIT_SCHEMA,
    INITIAL_REVISION,
    MAX_EDIT_BYTES,
    OUTCOMES,
    Cause,
)
from .cli.core_edit_schema import edit_operations
from .cli.core_explorer_identity import FingerprintResult, unpack_fingerprint
from .cli.core_help import IDENTIFIER_FORMATS
from .cli.core_json import CoreError, as_text_list
from .cli.core_schema import contract_definitions
from .explorer_mcp_session import (
    _contract_revision_call,
    _freshness_reason,
    _Mode,
    _Session,
    _session_of,
)
from .explorer_queries import Row, query


def _tax(code: str, summary: str, symptoms: str, detection: str, recovery: str) -> dict[str, str]:
    return {
        "code": code,
        "summary": summary,
        "symptoms": symptoms,
        "detection": detection,
        "recovery": recovery,
    }


_CODE_TOOLS = frozenset({"code_search", "code_source", "call_paths", "change_impact"})

_TAXONOMY_ENTRIES: Final[tuple[dict[str, str], ...]] = (
    _tax(
        "missing_registration",
        "No ArchKeel MCP server is registered in the coding-agent client configuration.",
        "Agent sees no archkeel MCP tools in a fresh session; only SKILL.md is present.",
        "Host-side config check (`codex mcp list`, `.mcp.json`); skill install skips MCP.",
        (
            "Register `archkeel-mcp --root <repo>` (`codex mcp add archkeel -- "
            "/abs/path/to/archkeel-mcp --root /abs/path/to/repo`) and reload."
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
        "Start a fresh client session or reload MCP servers so the client spawns `archkeel-mcp`.",
    ),
    _tax(
        "connection_failure",
        "Client failed to start `archkeel-mcp` or the stdio handshake exited.",
        "Client reports startup error/broken pipe, or `archkeel-mcp` exits 2 before serving tools.",
        (
            "Run `archkeel-mcp --root <repo>` in a shell to read stderr "
            "(`CoreBinaryNotFound`, `TargetRefused`, invalid config)."
        ),
        (
            "Fix pinned binary path, build/bundle `archkeel-core` (`make core`), and "
            "point `--root` at a committed Git repo."
        ),
    ),
    _tax(
        "missing_optional_dependency",
        "The Python environment running `archkeel-mcp` lacks the optional `mcp` (`fastmcp`) extra.",
        "`archkeel-mcp` exits 2 with: `Install the MCP extra: pip install 'archkeel[mcp]'`.",
        "Check whether `fastmcp` is installed in the configured Python environment.",
        "Run `pip install 'archkeel[mcp]'` in the target env, or `uv sync --extra mcp` in git.",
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
            "Restart `archkeel-mcp` with `--root <repo>` (and `--system` for multi-part "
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


@cache
def contract_edit_schema_summary() -> Row:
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


def _read_mcp_json_archkeel(mcp_json_path: Path) -> dict[str, object] | None:
    try:
        data = json.loads(mcp_json_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    servers = data.get("mcpServers") if isinstance(data, dict) else None
    entry = servers.get("archkeel") if isinstance(servers, dict) else None
    return entry if isinstance(entry, dict) else None


def _fastmcp_available() -> bool:
    prefix = Path(sys.prefix)
    ver = f"python{sys.version_info.major}.{sys.version_info.minor}"
    candidates = (
        prefix / "lib" / ver / "site-packages",
        prefix / "lib64" / ver / "site-packages",
        prefix / "Lib" / "site-packages",
    )
    return any((base / "fastmcp" / "__init__.py").is_file() for base in candidates)


def diagnose_host_setup(
    root: Path,
    *,
    mcp_executable: str | None = None,
    configured_root: Path | None = None,
    mcp_json_path: Path | None = None,
    expected_tools_loaded: bool | None = None,
) -> Row:
    """Run local host checks without claiming visibility into an unconnected client's memory."""
    resolved_root = root.resolve()
    has_fastmcp = _fastmcp_available()
    core_info = _core_identity()
    issues: list[Row] = []

    if not has_fastmcp:
        issues.append(diagnostic_entry("missing_optional_dependency"))
    if not core_info["available"]:
        issues.append(
            diagnostic_entry("connection_failure", detail=f"Core unavailable: {core_info['error']}")
        )

    configured = configured_root is not None
    if mcp_json_path is not None and mcp_json_path.is_file():
        configured = _read_mcp_json_archkeel(mcp_json_path) is not None
        if not configured:
            issues.append(
                diagnostic_entry(
                    "missing_registration", detail=f"No 'archkeel' in {mcp_json_path}."
                )
            )

    if configured_root is not None and configured_root.resolve() != resolved_root:
        issues.append(
            diagnostic_entry(
                "wrong_worktree",
                detail=(
                    f"Configured --root is {configured_root.resolve()}, expected {resolved_root}."
                ),
            )
        )
    if configured and expected_tools_loaded is False:
        issues.append(diagnostic_entry("configured_server_not_loaded"))

    return {
        "client_session_visibility": "host_only_cannot_inspect_running_client_memory",
        "worktree": str(resolved_root),
        "has_contract": (resolved_root / ".archkeel.json").is_file(),
        "has_scan_config": (resolved_root / "archkeel.toml").is_file(),
        "fastmcp_installed": has_fastmcp,
        "mcp_executable": mcp_executable or shutil.which("archkeel-mcp"),
        "native_core": core_info,
        "mcp_configured": (
            configured if (configured_root is not None or mcp_json_path is not None) else None
        ),
        "issues": issues,
        "ready": has_fastmcp and bool(core_info["available"]) and not issues,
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
    snapshot_path, _, _ = active.current()
    overview_row = query(snapshot_path, resolved_root, "overview", {"limit": 1})
    raw_artifact, raw_ident = overview_row.get("artifact"), overview_row.get("identity")
    artifact: Row = dict(raw_artifact) if isinstance(raw_artifact, dict) else {}
    identity: Row = dict(raw_ident) if isinstance(raw_ident, dict) else {}

    snapshot_kind = artifact.get("kind")
    session_mode = active.mode
    rescan = active.has_rescan_recipe()
    fresh_supported, fresh_reason = _freshness_reason(session_mode, rescan)
    verdict_freshness: object = None
    verdict_kind: object = "target" if snapshot_kind == "target" else None
    if snapshot_kind != "target":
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
            "verification_queries": snapshot_kind == "verification",
            "system_scope": session_mode == _Mode.LIVE_SYSTEM,
            "story_playback": "story_read" in registered_tools,
            "story_save": "story_save" in registered_tools,
        },
        "contract_edit_schema": contract_edit_schema_summary(),
    }
