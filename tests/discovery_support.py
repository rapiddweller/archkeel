# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The real Discovery scan of a committed tree: the request that `explore --discovery` sends."""

from __future__ import annotations

import json
from collections.abc import Mapping
from pathlib import Path

from corpus_support import commit_tree

from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_document import read_document
from archkeel.exchange.core_frame_gaps import _require_completed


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
    report = scan_request.ScanOptions(topology=True, explorer=True)
    request = scan_request._request(report, project)
    request["mode"] = "discovery"
    if code_index:
        request["code_index"] = True
    scan_request.confirm(binary)
    stdout, status = scan_request.exchange(
        str(binary),
        "scan",
        json.dumps(request).encode(),
        max_output_bytes=scan_request.SCAN_RESPONSE_BYTES,
    )
    assert status in (0, 3), status
    frame, _ = read_document(stdout, True)
    assert frame["mode"] == "discovery"
    _require_completed(frame)
    return frame
