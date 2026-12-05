# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Write a draft only when the user runs `init`."""

import json

from .core_arguments import Options
from .core_binding import ProjectRoot
from .core_exit import Outcome, envelope, exit_for
from .core_frame import CoreCommand as Command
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


def _run_init(as_json: bool, options: Options) -> int:
    """The command `archkeel init`: draft the files, or refuse and write nothing."""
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
