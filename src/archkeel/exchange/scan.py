# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Build and bind the scan request shared by commands and live sessions."""

from __future__ import annotations

import json
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

from ..git.repository import identity
from .core_binary import confirm
from .core_binding import CONTRACT_FILE, ProjectRoot, request_started_ns
from .core_document import read_discovery
from .core_frame import CoreFrame, read_frame
from .native_scan import SCAN_PROTOCOL, SCAN_RESPONSE_BYTES, exchange, scan_progress


@dataclass(frozen=True, slots=True, kw_only=True)
class ScanOptions:
    """Core scan switches. The project supplies the resolved configuration path."""

    config_given: bool = False
    topology: bool = False
    explorer: bool = False
    timings: bool = False
    system: bool = False
    discovery: bool = False


def _request(options: ScanOptions, project: ProjectRoot) -> dict[str, object]:
    """The scan identity that the core answers, with the parts of the page."""
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "mode": "verification",
        "root": str(project.path),
        "config": project.config,
        "discover_root": project.discover,
    }
    if (claim := identity(project.path)) is not None:
        request["git_head"], request["dirty"] = claim
    if options.topology:
        request["topology"] = True
    if options.explorer:
        request["explorer"] = True
    if options.timings:
        request["timings"] = True
    if options.system:
        # The core reads the root tree and finds the other parts from the configuration of any part.
        request["system"] = True
    if not options.config_given and not (project.path / project.config).exists():
        request["config_optional"] = True
    return request


def explorer_scan(
    options: ScanOptions, target: ProjectRoot, binary: Path, *, code_index: bool = False
) -> tuple[bytes, CoreFrame | Mapping[str, object]]:
    """Run the same Explorer scan for CLI and MCP."""
    report = ScanOptions(
        config_given=options.config_given,
        topology=True,
        explorer=True,
        system=options.system,
    )
    if options.discovery:
        request = _request(report, target)
        request["mode"] = "discovery"
        if code_index:
            request["code_index"] = True
        confirm(binary)
        with scan_progress(target.path):
            stdout, status_code = exchange(
                str(binary),
                "scan",
                json.dumps(request).encode(),
                max_output_bytes=SCAN_RESPONSE_BYTES,
            )
        return stdout, read_discovery(stdout, status_code, request)
    return exchange_scan(report, target, binary, [])


def use_discovery(project: ProjectRoot, options: ScanOptions) -> bool:
    """Choose one live scan mode for Studio and MCP. Explicit requests take priority."""
    configured = (project.path / project.config).is_file()
    if not configured and options.config_given:
        raise ValueError("choose an existing Explorer configuration with --config")
    if options.discovery or options.system:
        return options.discovery
    contract = project.path / CONTRACT_FILE
    if not contract.exists() and not contract.is_symlink():
        return True
    return not configured and contract.is_file() and project.root_contract_scan() is None


def exchange_scan(
    options: ScanOptions, project: ProjectRoot, binary: Path, sink: list[bytes]
) -> tuple[bytes, CoreFrame]:
    """Request and bind a core frame before delivery or publication."""
    request = _request(options, project)
    confirm(binary)  # a bundled core is checked again immediately before it starts (#1095)
    started_ns = request_started_ns()
    payload = json.dumps(request).encode()
    with scan_progress(project.path):
        if not options.timings:  # #659: the phase seconds come on standard error only if asked
            stdout, status_code = exchange(
                str(binary), "scan", payload, max_output_bytes=SCAN_RESPONSE_BYTES
            )
        else:
            stdout, status_code = exchange(
                str(binary), "scan", payload, stderr_sink=sink, max_output_bytes=SCAN_RESPONSE_BYTES
            )
    frame = read_frame(
        stdout,
        status_code,
        scan=True,
        require_protocol=True,
        request=request,
        started_ns=started_ns,
    )
    return stdout, frame
