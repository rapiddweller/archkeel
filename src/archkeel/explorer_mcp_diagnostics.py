# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Session diagnostics, host setup checks, and Core-derived edit schema guidance for MCP."""

from __future__ import annotations

import hashlib
import json
import re
import shutil
import sys
from collections.abc import Callable, Sequence
from functools import cache
from pathlib import Path
from typing import Final, Protocol

from .cli.core_binary import installed_version, locate_core
from .cli.core_contract import (
    _EDIT_SCHEMA,
    AUTHORIZATION,
    INITIAL_REVISION,
    MAX_EDIT_BYTES,
    OUTCOMES,
    Cause,
)
from .cli.core_help import CONTRACT_OPERATIONS
from .cli.core_json import CoreError
from .cli.core_schema import schema_file
from .explorer_mcp_session import (
    _contract_revision_call,
    _FingerprintResult,
    _Session,
    _session_of,
    _unpack_fingerprint,
)
from .explorer_queries import Row, query

EXISTING_MCP_TOOLS: Final[tuple[str, ...]] = (
    "overview",
    "map",
    "children",
    "search",
    "relations",
    "evidence",
    "source",
    "story",
    "verdict",
    "verify",
    "findings",
    "unknowns",
    "windows",
    "rules",
    "proposals",
    "verification",
    "rescan",
    "rule_catalog",
    "stories",
    "story_read",
    "story_save",
    "contract_revision",
    "contract_read",
    "contract_edit",
)


def _tax(code: str, summary: str, symptoms: str, detection: str, recovery: str) -> dict[str, str]:
    return {
        "code": code,
        "summary": summary,
        "symptoms": symptoms,
        "detection": detection,
        "recovery": recovery,
    }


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
_OPERATION_LINE: Final = re.compile(r"^\s{2}([a-z_]+)\s+(\{[^}]+\}|.+\})\s*(.*)$")


class _ToolServer(Protocol):
    """Minimal tool-registration surface shared by FastMCP and test doubles."""

    def tool(self, fn: Callable[..., object]) -> object: ...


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


def _parse_operations_text(text: str) -> tuple[list[Row], dict[str, str]]:
    operations: list[Row] = []
    formats: dict[str, str] = {}
    in_formats = False
    for raw_line in text.splitlines():
        if raw_line.strip() == "identifier formats:":
            in_formats = True
            continue
        if in_formats:
            if ":" in raw_line:
                label, value = raw_line.strip().split(":", 1)
                formats[label.strip()] = value.strip()
            continue
        match = _OPERATION_LINE.match(raw_line)
        if match:
            op, shape, note = match.groups()
            row: Row = {"op": op, "shape": shape}
            cleaned_note = note.strip()
            if cleaned_note:
                row["note"] = cleaned_note
            operations.append(row)
    return operations, formats


@cache
def contract_edit_schema_summary() -> Row:
    """Derive authoritative `contract_edit` schema guidance from Core schemas and constants."""
    schema_doc = json.loads(schema_file("archkeel-contract-6.schema.json").read_text("utf-8"))
    defs = schema_doc.get("$defs", {})
    operations, identifier_formats = _parse_operations_text(CONTRACT_OPERATIONS)

    def _enum_values(name: str) -> list[str]:
        raw = defs.get(name, {}).get("enum", [])
        return [str(item) for item in raw] if isinstance(raw, list) else []

    def _pattern(name: str) -> str | None:
        raw = defs.get(name, {}).get("pattern")
        return raw if isinstance(raw, str) else None

    marker = _enum_values("Marker")
    return {
        "schema_version": _EDIT_SCHEMA,
        "contract_schema": marker[0] if marker else "archkeel-contract-6",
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
        "operations": operations,
        "identifier_formats": identifier_formats,
        "identifier_patterns": {
            name: pattern
            for name in ("ItemBinding", "OperationRef", "Slug", "Name")
            if (pattern := _pattern(name)) is not None
        },
        "decided_by_values": _enum_values("DecidedBy"),
        "lifecycle_values": _enum_values("Lifecycle"),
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


def _freshness_reason(session_mode: str, can_rescan: bool) -> tuple[bool, str]:
    if session_mode == "discovery":
        return False, ("Discovery rescan refreshes observations without verification or a verdict.")
    if session_mode == "target":
        return False, (
            "Target mode reads declared contract intent only; rescan() refreshes the target "
            "contract projection without collecting source code or running verification."
        )
    if session_mode == "pinned_snapshot":
        return False, (
            "Session is pinned to a static snapshot file; rescan() is disabled. Start "
            "archkeel-mcp with --root (and optionally --system or --config) for live verification."
        )
    if can_rescan:
        return True, (
            "Live session supports rescan() to run a fresh verification scan and atomically "
            "swap the active snapshot."
        )
    return False, "This MCP session has no rescan recipe configured."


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
    source: Path | _Session,
    root: Path,
    *,
    fingerprint: Callable[[], _FingerprintResult] | None = None,
    registered_tools: Sequence[str] | None = None,
    expected_root: str = "",
    core_binary_path: Path | None = None,
) -> Row:
    """Collect authoritative MCP session identity, capabilities, schema, and diagnostics."""
    active = _session_of(source)
    resolved_root = root.resolve()
    snapshot_path, _, _ = active.current()
    overview_row = query(snapshot_path, resolved_root, "overview", {"limit": 1})
    raw_artifact, raw_ident = overview_row.get("artifact"), overview_row.get("identity")
    artifact: Row = dict(raw_artifact) if isinstance(raw_artifact, dict) else {}
    identity: Row = dict(raw_ident) if isinstance(raw_ident, dict) else {}

    snapshot_kind = artifact.get("kind")
    session_mode = "target" if snapshot_kind == "target" and not active.pinned else active.mode
    fresh_supported, fresh_reason = _freshness_reason(session_mode, active.can_rescan())
    verdict_freshness: object = None
    verdict_kind: object = "target" if snapshot_kind == "target" else None
    if snapshot_kind != "target":
        current, digests = _unpack_fingerprint(fingerprint)
        v_row = query(snapshot_path, resolved_root, "verdict", {}, current=current, digests=digests)
        verdict_freshness, verdict_kind = v_row.get("freshness"), v_row.get("kind")

    core_info = _core_identity(core_binary_path or active.binary)
    live_rev_row = _contract_revision_call(resolved_root)
    live_revision = live_rev_row.get("revision")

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

    tools = list(registered_tools) if registered_tools is not None else list(EXISTING_MCP_TOOLS)
    core_ok = bool(core_info["available"])
    return {
        "server_version": installed_version(),
        "native_core": core_info,
        "bound_worktree": str(resolved_root),
        "config": active.config,
        "session_mode": session_mode,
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
        "worktree_match": worktree_match,
        "worktree_diagnostic": worktree_diagnostic,
        "available_tools": tools,
        "capabilities": {
            "contract_read": core_ok,
            "contract_edit": core_ok,
            "contract_edit_authorizes": False,
            "target_projection_rescan": session_mode == "target" and active.can_rescan(),
            "fresh_verification_rescan": fresh_supported,
            "verification_queries": snapshot_kind == "verification",
            "system_scope": session_mode == "live_system",
            "story_playback": True,
        },
        "contract_edit_schema": contract_edit_schema_summary(),
        "diagnostic_taxonomy": diagnostic_taxonomy(),
    }


def register_session_diagnostics(
    server: _ToolServer,
    source: Path | _Session,
    root: Path,
    fingerprint: Callable[[], _FingerprintResult] | None = None,
    *,
    registered_tools: Sequence[str] | None = None,
) -> None:
    """Register the `session_info` diagnostic tool on an MCP server."""
    tool_names = tuple(dict.fromkeys([*(registered_tools or EXISTING_MCP_TOOLS), "session_info"]))

    def session_info(expected_root: str = "") -> Row:
        """Inspect MCP server version, Core binary identity, session mode, and diagnostics."""
        return session_diagnostics(
            source,
            root,
            fingerprint=fingerprint,
            registered_tools=tool_names,
            expected_root=expected_root,
        )

    server.tool(session_info)
