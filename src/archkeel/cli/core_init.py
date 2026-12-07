# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Write a draft only when the user runs `init`."""

import json

from .core_arguments import Options
from .core_binding import ProjectRoot
from .core_exit import Outcome, envelope, exit_for
from .core_frame import CoreCommand as Command
from .init_discovery import derive, write_draft
from .init_draft import CONFIG, DOCUMENT, Draft, draft, write_missing


def _layout(result: Draft) -> str:
    return {
        "python": "package",
        "rust": "Cargo",
        "typescript": "TypeScript",
        "dart": "Dart package",
    }.get(result.language, result.language)


def _interfaces(result: Draft) -> str:
    if result.interfaces:
        stated, open_ = result.stated, len(result.interfaces) - result.stated
        words = [f"{stated} stated by a PyO3 binding (AD-784)"] if stated else []
        words += [f"{open_} open (each names a spec file); confirm each"] if open_ else []
        return f"Interfaces: {'; '.join(words)}."
    return (
        "Interfaces: none drafted. A crossing needs a schema file (OpenAPI, proto, ...); add "
        "`interfaces` to the system document by hand."
    )


def _run_snapshot(as_json: bool, options: Options) -> int:
    """`archkeel init --from-snapshot`: marker-6 documents from a Discovery snapshot."""
    if options.from_snapshot is None or options.out is None:
        raise ValueError("--from-snapshot and --out go together")
    derived = derive(options.from_snapshot, ProjectRoot.top(options.root).path)
    files = write_draft(options.out, derived)
    code = exit_for(Outcome.COMPLETED, None, baseline=False)
    counts = derived.gap_counts()
    if as_json:
        document = envelope(Command.INIT, Outcome.COMPLETED, None, code) | {"files": files}
        document |= {"proposed_grants": len(derived.edges), "gaps": counts}
        document |= {"proposed_operations": len(derived.operations)}
        print(json.dumps(document))
        return code
    print(f"Drafted {len(files)} files in {options.out} from the snapshot {options.from_snapshot}:")
    print("\n".join(f"  {name}" for name in files))
    print(
        "The documents hold the intent skeleton only. The sidecar holds "
        f"{len(derived.edges)} proposed grants and {len(derived.operations)} proposed operations."
    )
    for name, causes in counts.items():
        print(f"  gaps {name}: " + ", ".join(f"{cause} {count}" for cause, count in causes.items()))
    return code


def _run_init(as_json: bool, options: Options) -> int:
    """The command `archkeel init`: draft the files, or refuse and write nothing."""
    if options.from_snapshot is not None or options.out is not None:
        return _run_snapshot(as_json, options)
    root, shape = ProjectRoot.top(options.root).path, options.shape()
    result = draft(root, shape=shape)
    files = write_missing(root, result)
    if not files:
        raise FileExistsError(
            f"every file of the draft exists in {root} already; init replaces none"
        )
    code = exit_for(Outcome.COMPLETED, None, baseline=False)
    if as_json:
        document = envelope(Command.INIT, Outcome.COMPLETED, None, code) | {"files": files}
        document |= {"components": result.components, "language": result.language}
        document |= {"parts": result.parts, "interfaces": result.interfaces, "note": result.note}
        print(json.dumps(document))
        return code
    what = f"a system of {len(result.parts)} parts" if result.parts else _layout(result) + " layout"
    print(f"Drafted {len(files)} files for {result.language} ({what}):")
    for name in files:
        print(f"  {name}")
    if result.parts:
        print(f"Parts: {', '.join(result.parts)}")
        print(_interfaces(result))
    print(f"Components ({len(result.components)}): {', '.join(result.components)}")
    if result.note:
        print(f"Note: {result.note}")
    print(
        "Every responsibility is a TODO. Read each rule of the preset, then run"
        if shape
        else "Every responsibility and rationale is a TODO. "
        "Replace each with your decision, then run"
    )
    config = (
        ""
        if result.entry == CONFIG or not (root / CONFIG).exists()
        else f" --config {result.entry}"
    )
    print(f"  archkeel validate{config}\nGuide: {DOCUMENT}")
    return code
