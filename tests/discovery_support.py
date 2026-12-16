# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The real Discovery scan of a committed tree: the request that `explore --discovery` sends."""

from __future__ import annotations

import json
from collections.abc import Mapping
from pathlib import Path

from corpus_support import commit_tree

from archkeel.cli import core_only
from archkeel.cli.core_arguments import Options
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_document import read_discovery
from archkeel.cli.core_frame import CoreCommand


def discover(
    root: Path, binary: Path, config: str | None = None, *, code_index: bool = False
) -> Mapping[str, object]:
    """The Discovery frame of `root`. `config` is the text of a new `archkeel.toml`.

    Discovery drafts no configuration (the core reads the one that the project has), so a tree
    without `archkeel.toml` names its scan here.
    """
    if config is not None:
        (root / "archkeel.toml").write_text(config)
    commit_tree(root)
    project = ProjectRoot.of(root, None)
    report = Options(
        command=CoreCommand.REPORT, config=project.config, topology=True, explorer=True
    )
    request = core_only._request(report, project)
    request["mode"] = "discovery"
    if code_index:
        request["code_index"] = True
    core_only.confirm(binary)
    stdout, status = core_only.exchange(
        str(binary),
        "scan",
        json.dumps(request).encode(),
        max_output_bytes=core_only.SCAN_RESPONSE_BYTES,
    )
    return read_discovery(stdout, status, request)
