# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish a verified native report and serve its snapshot on loopback."""

from __future__ import annotations

import hashlib
import json
import os
import sqlite3
import sys
import uuid
import webbrowser
from collections.abc import Callable, Iterable, Mapping
from contextlib import ExitStack
from pathlib import Path

from archkeel.explorer_queries import populate, system_map_edges
from archkeel.explorer_store import (
    SnapshotIdentity,
    cache_path,
    open_snapshot,
    publish_snapshot,
    repository_writer,
    snapshot_lease,
)
from archkeel.explorer_verdict import Basis, Finding, Unknown, VerdictRows

from .core_arguments import Options, OutputMode
from .core_binary import locate_core
from .core_binding import ProjectRoot
from .core_exit import Outcome, envelope, exit_for, rule_views, verdict_view
from .core_explorer_http import _ExplorerServer
from .core_explorer_identity import _fingerprint, current_identity
from .core_frame import CoreError, CoreFrame, GapKind, RuleStatus
from .core_json import as_object, as_text, as_texts
from .core_target import publish_target, read_contract

_REPORT_CACHE_BYTES = 64 << 20
_ReportPresentation = Callable[[str | None, Mapping[str, object]], tuple[str, tuple[str, bytes]]]


def _verdict_rows(
    frame: CoreFrame,
    document: Mapping[str, object],
    digests: Mapping[str, str],
    assessed: Iterable[str],
) -> VerdictRows:
    """Copy the verdict rows of the frame. The core decided them; nothing is decided again."""
    topology = frame.topology
    if topology is None:
        raise CoreError("the core did not give Explorer topology")

    def place(keys: tuple[str, ...]) -> str | None:
        return next(
            (f"{found.path}:{found.line}" for key in keys if (found := frame.locations.get(key))),
            None,
        )

    findings = tuple(
        Finding(
            rule,
            detail.source if detail.target is None else f"{detail.source} -> {detail.target}",
            place(detail.evidence),
            {
                "observed": Basis.PROVEN,
                "declared": Basis.DECLARED,
                "unspecified": Basis.UNKNOWN,
            }[as_text(detail.published["evidence_origin"], "detail.evidence_origin")]
            if detail.published is not None
            else Basis.UNKNOWN,
            tuple(
                sorted(
                    {
                        as_text(component, "detail.component")
                        for component in (
                            detail.published.get("source_component"),
                            detail.published.get("target_component"),
                            *(
                                part
                                for step in detail.path or ()
                                for part in (step.source_component, step.target_component)
                            ),
                        )
                        if component is not None
                    }
                )
            )
            if detail.published is not None
            else (),
            detail.published,
        )
        for rule, details in frame.details.items()
        for detail in details
    )
    unknowns = (
        *(Unknown(gap.kind, gap.subject, gap.reason, None, part=gap.part) for gap in frame.gaps),
        *(
            Unknown(
                gap.kind,
                ", ".join(gap.subjects),
                gap.reason,
                place(gap.evidence),
                fact_id=gap.id,
                evidence=gap.evidence,
                part=gap.part,
                subjects=gap.subjects,
                detail=gap.detail,
            )
            for gap in frame.collection_gaps
        ),
    )
    digest = document.get("contract_digest")
    # Approved windows can bind launch files outside the scanned module roots.
    freshness_inputs = digests if frame.premises.approvals else assessed
    return VerdictRows(
        frame.status.value,
        exit_for(Outcome.VERDICT, frame, baseline=False),
        sum(1 for count in frame.violations.values() if count),
        sum(1 for verdict in frame.rules.values() if verdict.status is RuleStatus.UNKNOWN),
        None if digest is None else as_text(digest, "contract_digest"),
        as_texts(document.get("rule_rationales", {}), "rule_rationales"),
        findings,
        unknowns,
        {
            name: digests[name]
            for name in sorted(set(freshness_inputs))
            if len(digests.get(name, "")) == 64
        },
        frame.excluded_sources,
        tuple(rule_views(frame)),
        verdict_view(frame),
    )


def _publish(
    path: Path,
    project: ProjectRoot,
    binary: Path,
    snapshot: SnapshotIdentity,
    digests: dict[str, str],
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    observed: bool,
) -> None:
    _, frame = scan(project)
    if observed:
        if not isinstance(frame, Mapping):
            raise CoreError("the core did not give a Discovery frame")
        document = dict(frame)
        topology: dict[str, object] = {
            "version": 1,
            "components": [],
            "modules": [],
            "edges": [],
            "explorer": document["explorer"],
            "locations": document["locations"],
            "observed_only": True,
            "verdict": None,
        }

        def build_discovery(connection: sqlite3.Connection) -> None:
            populate(connection, topology, project.path)
            connection.execute("CREATE TABLE frame(document TEXT NOT NULL)")
            connection.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))
            if _fingerprint(project, binary, discovery=True)[0] != snapshot:
                raise CoreError("the project changed during Discovery")

        publish_snapshot(path, snapshot, build_discovery, "UNKNOWN", system_edges=system_map_edges)
        return
    if not isinstance(frame, CoreFrame):
        raise CoreError("the core did not give a Verification frame")
    refused = next((gap for gap in frame.gaps if gap.kind is GapKind.COLLECT), None)
    if frame.topology is None:
        raise CoreError(refused.reason if refused else "the core did not give Explorer topology")
    document = dict(frame.document)
    topology = dict(as_object(document["topology"], "frame.topology"))
    topology["explorer"] = document.get("explorer", [])
    topology["locations"] = document.get("locations", {})
    if "system" in document:
        system = as_object(document["system"], "frame.system")
        rows = system.get("interfaces")
        if not isinstance(rows, list):
            raise CoreError("the core frame has invalid system interfaces")
        part_rows = system.get("parts")
        if not isinstance(part_rows, list):
            raise CoreError("the core frame has invalid system parts")
        parts = {
            as_text(as_object(part, "system.parts[]")["id"], "system.parts.id")
            for part in part_rows
        }
        topology["system_parts"] = part_rows
        interfaces = []
        for item in rows:
            fields = as_object(item, "system.interfaces[]")
            row = dict(fields)
            source = as_text(row["source"], "system.interfaces.source")
            target = as_text(row["target"], "system.interfaces.target")
            if source in parts and target in parts:
                interfaces.append(row)
        topology["interfaces"] = interfaces
    collect = as_object(as_object(document["self_test"], "self_test")["collect"], "collect")
    contract_files = as_object(collect["contract_files"], "contract_files")
    paths = {module.path for module in frame.topology.modules}
    paths.update(contract_files)
    if any(len(digests.get(path, "")) != 64 for path in paths):
        raise CoreError("some assessed files are outside the Explorer fingerprint")
    coverage = "complete" if frame.topology.complete and not frame.topology.truncated else "UNKNOWN"

    assessed = {*paths, Path(project.config).as_posix()}
    rows = _verdict_rows(frame, document, digests, assessed)

    def build(connection: sqlite3.Connection) -> None:
        display = topology | {
            "verdict": frame.status.value,
            "observed_only": False,
        }
        populate(connection, display, project.path, rows)
        connection.execute("CREATE TABLE frame(document TEXT NOT NULL, html TEXT)")
        connection.execute("INSERT INTO frame VALUES (?, ?)", (json.dumps(document), frame.html))
        if _fingerprint(project, binary)[0] != snapshot:
            raise CoreError("the project changed during the Explorer scan; run explore again")

    publish_snapshot(path, snapshot, build, coverage, system_edges=system_map_edges)


def _cache_location(root: Path, snapshot: SnapshotIdentity) -> Path:
    default = Path.home() / ".cache"
    cache = (Path(os.environ.get("XDG_CACHE_HOME") or default) / "archkeel" / "explorer").resolve()
    if cache.is_relative_to(root):
        raise CoreError("the Explorer cache must be outside the project root")
    return cache_path(cache, root, snapshot)


def _ensure_snapshot(
    project: ProjectRoot,
    binary: Path,
    snapshot: SnapshotIdentity,
    digests: dict[str, str],
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    observed: bool,
    lease: ExitStack | None = None,
) -> Path:
    base = _cache_location(project.path, snapshot)
    path = base.with_name(f"{base.stem}-{uuid.uuid4().hex}.sqlite3")
    path.parent.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    if lease is not None:
        lease.enter_context(snapshot_lease(path))
    with repository_writer(path):
        _publish(
            path,
            project,
            binary,
            snapshot,
            digests,
            scan,
            observed=observed,
        )
    return path


def _prepare_snapshot(
    project: ProjectRoot,
    binary: Path,
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    observed: bool,
    lease: ExitStack | None = None,
) -> tuple[Path, SnapshotIdentity]:
    snapshot, digests = _fingerprint(project, binary, discovery=observed)
    path = _ensure_snapshot(
        project, binary, snapshot, digests, scan, observed=observed, lease=lease
    )
    return path, snapshot


def prepare_target(
    root: Path, lease: ExitStack, binary: Path | None = None
) -> tuple[Path, SnapshotIdentity]:
    """Read declared intent and publish it without collecting source."""
    binary = binary or locate_core()
    contract = read_contract(root, binary)
    with binary.open("rb") as stream:
        policy = hashlib.file_digest(stream, "sha256").hexdigest()
    snapshot = SnapshotIdentity(contract.revision.digest, policy, "target")
    base = _cache_location(root, snapshot)
    path = base.with_name(f"{base.stem}-{uuid.uuid4().hex}.sqlite3")
    path.parent.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    lease.enter_context(snapshot_lease(path))
    with repository_writer(path):
        publish_target(path, root, snapshot, contract)
    return path, snapshot


def launch_target(options: Options, mode: OutputMode, project: ProjectRoot, binary: Path) -> int:
    """Publish a target and serve it through the existing Explorer."""
    with ExitStack() as lease:
        path, snapshot = prepare_target(project.path, lease, binary)
        return _launch_snapshot(options, mode, project, binary, snapshot, path, None)


def launch(
    options: Options,
    mode: OutputMode,
    project: ProjectRoot,
    binary: Path,
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    present_report: _ReportPresentation | None,
) -> int:
    """Scan and publish a new snapshot, then start the local Explorer."""
    with ExitStack() as lease:
        path, snapshot = _prepare_snapshot(
            project, binary, scan, observed=present_report is None, lease=lease
        )
        return _launch_snapshot(options, mode, project, binary, snapshot, path, present_report)


def _launch_snapshot(
    options: Options,
    mode: OutputMode,
    project: ProjectRoot,
    binary: Path,
    snapshot: SnapshotIdentity,
    path: Path,
    present_report: _ReportPresentation | None,
) -> int:

    def confirm_snapshot() -> None:
        if options.target:
            return
        if _fingerprint(project, binary, discovery=present_report is None)[0] != snapshot:
            raise CoreError("the project changed after the Explorer scan; run explore again")

    cached_report: tuple[str, tuple[str, bytes]] | None = None

    def report() -> tuple[str, tuple[str, bytes]]:
        nonlocal cached_report
        confirm_snapshot()
        if present_report is None:
            raise CoreError("the core did not give the native report")
        if cached_report is None:
            try:
                with open_snapshot(path, snapshot) as connection:
                    row = connection.execute("SELECT document, html FROM frame").fetchone()
                if row is None:
                    raise CoreError("the Explorer snapshot has no report frame")
                document = as_object(json.loads(as_text(row["document"], "frame")), "frame")
            except (sqlite3.Error, ValueError) as error:
                raise CoreError("the Explorer snapshot report cannot be read") from error
            page = None if row["html"] is None else as_text(row["html"], "report HTML")
            result = present_report(page, document)
            confirm_snapshot()
            if len(result[0].encode("utf-8")) + len(result[1][1]) <= _REPORT_CACHE_BYTES:
                cached_report = result
            return result
        return cached_report

    code = exit_for(Outcome.COMPLETED, None, baseline=False)
    with (
        open_snapshot(path, snapshot),
        _ExplorerServer(
            path,
            project.path,
            report if present_report else None,
            options.port,
            confirm_snapshot,
            None
            if options.target
            else lambda: current_identity(project, binary, discovery=present_report is None),
        ) as server,
    ):
        confirm_snapshot()
        url = f"http://127.0.0.1:{server.server_port}/"
        if mode is OutputMode.JSON:
            result = envelope("explore", Outcome.COMPLETED, None, code) | {
                "url": url,
                "snapshot": str(path),
                "root": str(project.path),
            }
            print(json.dumps(result), flush=True)
        else:
            print(
                f"ArchKeel Explorer: {url} (Ctrl-C to stop)\n"
                f"Snapshot: {path}\nRoot: {project.path}",
                flush=True,
            )
        if not options.no_open:
            try:
                webbrowser.open(url)
            except (OSError, webbrowser.Error) as error:
                print(f"Open {url} in your browser: {error}", file=sys.stderr)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
    return code
