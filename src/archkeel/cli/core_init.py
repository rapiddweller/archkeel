# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Write a draft only when the user runs `init`."""

import json
from contextlib import ExitStack
from pathlib import Path

from ..delivery.core_exit import Outcome, envelope, exit_for
from ..exchange.core_binary import locate_core
from ..exchange.core_binding import CONTRACT_FILE, ProjectRoot
from ..exchange.scan import ScanOptions
from ..explorer.draft.plan import Draft, measured_draft
from ..explorer.publish.prepare import prepare_live
from .commands import Command
from .core_arguments import Options
from .init_discovery import NeedsScan, create_contract, derive, skeleton, write_sidecar


def _plan(root: Path, out: Path, area: str | None) -> Draft:
    """The draft of the manifests, or the draft of a Discovery scan where they name no parts."""
    try:
        return skeleton(root, area)
    except NeedsScan:
        if (out / CONTRACT_FILE).exists():
            raise FileExistsError(
                f"{out} holds {CONTRACT_FILE} already; a draft replaces none"
            ) from None
    with ExitStack() as lease:
        project = ProjectRoot.of(root, None)
        options = ScanOptions(discovery=True)
        snapshot, _ = prepare_live(project, locate_core(), options, {}, lease=lease)
        return measured_draft(snapshot, root)


def _run_skeleton(as_json: bool, options: Options) -> int:
    """`archkeel init`: the marker-6 skeleton of the project."""
    root = ProjectRoot.top(options.root).path
    out = options.out or root
    plan = _plan(root, out, options.area)
    files = create_contract(out, plan)
    code = exit_for(Outcome.COMPLETED, None)
    if as_json:
        answer = {"files": files, "left_out": plan.as_json()["left_out"]}
        print(json.dumps(envelope(Command.INIT, Outcome.COMPLETED, None, code) | answer))
        return code
    print(f"Drafted {len(files)} files: the intent skeleton, no grant, nothing authorized:")
    print("\n".join(f"  {name}" for name in files))
    if plan.left_out is None:
        print("Not checked: folders that the verdict does not read. This draft used manifests.")
    for folder, count, reason in plan.left_out or ():
        print(f"Not in the draft: {folder} ({count} files): {reason}")
    print(
        "Review the revision in Git, run `archkeel studio` (note the printed Snapshot path), then "
        "`archkeel init --from-snapshot <SNAPSHOT> --out <FOLDER>`."
    )
    return code


def _run_snapshot(as_json: bool, options: Options) -> int:
    """`archkeel init --from-snapshot`: the sidecar of proposals from a published snapshot."""
    if options.from_snapshot is None or options.out is None:
        raise ValueError("--from-snapshot and --out go together")
    derived = derive(options.from_snapshot, ProjectRoot.top(options.root).path)
    files = write_sidecar(options.out, derived)
    code = exit_for(Outcome.COMPLETED, None)
    counts = derived.gap_counts()
    if as_json:
        document = envelope(Command.INIT, Outcome.COMPLETED, None, code) | {"files": files}
        document |= {"proposed_grants": len(derived.edges), "gaps": counts}
        document |= {"proposed_operations": len(derived.operations)}
        print(json.dumps(document))
        return code
    print(f"Wrote {', '.join(files)} in {options.out} from the snapshot {options.from_snapshot}.")
    print(
        f"{len(derived.edges)} proposed grants and {len(derived.operations)} proposed operations; "
        "no document of the contract changed."
    )
    for name, causes in counts.items():
        print(f"  gaps {name}: " + ", ".join(f"{cause} {count}" for cause, count in causes.items()))
    return code


def _run_init(as_json: bool, options: Options) -> int:
    """The command `archkeel init`: draft the files, or refuse and write nothing."""
    if options.from_snapshot is not None:
        return _run_snapshot(as_json, options)
    return _run_skeleton(as_json, options)
