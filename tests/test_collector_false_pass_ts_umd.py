# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A UMD script can publish a written name and still have open runtime effects (AD-1780)."""

from __future__ import annotations

import json
from hashlib import sha256
from pathlib import Path

import pytest
from core_support import run, runtime_status
from corpus_support import commit_tree
from test_collector_false_pass_sources import BASE

from archkeel.cli import core_only

BUNDLE = "node_modules/vendor/bundle.js"
PROVENANCE = "node_modules/vendor/PROVENANCE.md"
WRAPPER = """\
(function(factory){
  if(typeof exports==="object"&&typeof module!=="undefined"){
    module.exports=factory()
  }else if(typeof define==="function"&&define.amd){define([],factory)}else{
    var root;
    if(typeof window!=="undefined"){root=window}else if(typeof global!=="undefined"){root=global}
    else if(typeof self!=="undefined"){root=self}else{root=this}
    root.Vendor=factory()
  }
})(function(){BODY return {run:function(){return 1;}}});
"""
UMD_WINDOW = "UMD branch and factory effects are not statically bounded"


@pytest.mark.parametrize(
    ("allowed", "effect", "caller", "expected"),
    [
        pytest.param(False, "", "window.Vendor.run();", "FAIL", id="written-violation"),
        pytest.param(True, "", "window.Vendor.run();", "UNKNOWN", id="branch"),
        pytest.param(False, "", "window.open();", "UNKNOWN", id="platform-read"),
        pytest.param(
            False, "window.effect();", "window.Vendor.run();", "UNKNOWN", id="factory-call"
        ),
        pytest.param(
            False, "window.open=function(){return 9;};", "window.open();", "UNKNOWN", id="rebind"
        ),
    ],
)
def test_umd_effects_stay_open(
    tmp_path: Path, release_core: Path, allowed: bool, effect: str, caller: str, expected: str
) -> None:
    config = json.loads(BASE["tsconfig.json"])
    config["archkeel"] = {
        "scriptHost": "classic-browser",
        "scriptProviders": [{"source": BUNDLE, "provenance": PROVENANCE}],
    }
    contract = json.loads(BASE["architecture-contract.json"])
    contract["rules"].append(
        {
            "id": "VENDOR-SCOPE",
            "kind": "external_dependency_scope",
            "dependency": "vendor",
            "allowed_sources": ["app.src.a" if allowed else "app.src.b"],
            "rationale": "Keep the vendor in its assigned component.",
            "provenance": ["README.md"],
            "decided_by": "architect",
        }
    )
    bundle = WRAPPER.replace("BODY", effect)
    files = {
        **BASE,
        "tsconfig.json": json.dumps(config),
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.js": caller,
        BUNDLE: bundle,
        PROVENANCE: (
            "# Vendor 1.0.0 browser bundle\n\n"
            "Vendored from `vendor@1.0.0` (`dist/bundle.js`), https://example.org/vendor.\n"
            f"Bundle SHA-256: `{sha256(bundle.encode()).hexdigest()}`.\n"
            "SPDX license: `MIT`.\n"
        ),
    }
    for name, text in files.items():
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    commit_tree(tmp_path, BUNDLE, PROVENANCE)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, document = run("validate", "--root", str(tmp_path))
    frame = document["frame"]
    assert "VENDOR-SCOPE" in frame["rules"], document
    assert runtime_status(frame, "VENDOR-SCOPE") == expected
    if caller == "window.open();":
        assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", frame["rules"]
    assert any(
        window["cause"] == UMD_WINDOW and window["file"] == BUNDLE and window["line"] == 8
        for windows in frame["windows"].values()
        for window in windows
    ), frame["collection_gaps"]
