# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An import that the scan cannot resolve is a window, not a PASS (AD-2260 rules 3 and 4).

Consumer: `archkeel validate` on a TypeScript project, through the release core. The tests that
pinned code from a text, markup, and a change of a published global are deleted with the global
resolution (rule 11). A computed `import()` and a `data:` import are import-level doors that the
scan cannot bind, so they stay.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from test_cli_native_global_writes import MODULE, _project, _verdict

# Source of `b`, the status of the run, and the gap that must name the import.
UNBOUND = {
    "dynamic-import": (
        "declare const u: string; import(u);",
        "Computed dynamic_import cannot be resolved",
    ),
    "data-import": (
        'import("data:text/javascript,open=1");',
        "Unresolved module: data:text/javascript,open=1",
    ),
}


@pytest.mark.usefixtures("typescript_compiler")
@pytest.mark.parametrize("name", sorted(UNBOUND))
def test_an_import_that_cannot_be_bound_is_named_and_never_pass(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    source, reason = UNBOUND[name]
    code, document = _verdict(_project(tmp_path, MODULE + source, "window.open();\n"), release_core)
    gaps = [gap["reason"] for gap in document["frame"]["collection_gaps"]]
    assert reason in gaps, (name, gaps)
    assert (code, document["status"]) != (0, "PASS"), name
