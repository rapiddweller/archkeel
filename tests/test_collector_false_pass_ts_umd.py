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
OPAQUE_WINDOW = f"Runtime effects of declared script provider {BUNDLE} are not statically bounded"


def provider_files(bundle: str | None, digest: str | None) -> dict[str, str]:
    config = json.loads(BASE["tsconfig.json"])
    config["archkeel"] = {
        "scriptHost": "classic-browser",
        "scriptProviders": [{"source": BUNDLE, "provenance": PROVENANCE}],
    }
    files = {**BASE, "tsconfig.json": json.dumps(config)}
    if bundle is not None:
        files[BUNDLE] = bundle
    if digest is not None:
        files[PROVENANCE] = (
            "# Vendor 1.0.0 browser bundle\n\n"
            "Vendored from `vendor@1.0.0` (`dist/bundle.js`), https://example.org/vendor.\n"
            f"Bundle SHA-256: `{digest}`.\n"
            "SPDX license: `MIT`.\n"
        )
    return files


def write_project(path: Path, files: dict[str, str]) -> None:
    for name, text in files.items():
        target = path / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")
    commit_tree(path, *(name for name in (BUNDLE, PROVENANCE) if name in files))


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
    files = provider_files(bundle, sha256(bundle.encode()).hexdigest())
    files["architecture-contract.json"] = json.dumps(contract)
    files["src/a/a.js"] = caller
    write_project(tmp_path, files)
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


ACCEPTED_BUNDLE = WRAPPER.replace("BODY", "")


@pytest.mark.parametrize(
    ("bundle", "pinned", "line"),
    [
        pytest.param(ACCEPTED_BUNDLE, True, 8, id="recognized"),
        pytest.param(ACCEPTED_BUNDLE + ";\n", True, None, id="trailing-empty-statement"),
        pytest.param(
            ACCEPTED_BUNDLE.replace("})(function()", "})(/* same factory */ function()"),
            True,
            None,
            id="comment-in-wrapper",
        ),
        pytest.param(
            ACCEPTED_BUNDLE.replace("root.Vendor", 'root["Vendor"]'),
            True,
            None,
            id="bracket-publication",
        ),
        pytest.param("const unrelated = 1;\n", True, None, id="unrelated-bundle"),
        pytest.param("function broken(", True, None, id="syntax-error"),
        pytest.param(
            ACCEPTED_BUNDLE.replace("root.Vendor", "root.define"),
            True,
            None,
            id="loader-name",
        ),
        pytest.param(ACCEPTED_BUNDLE, False, None, id="wrong-digest"),
        pytest.param(ACCEPTED_BUNDLE, None, None, id="missing-provenance"),
        pytest.param(None, False, None, id="missing-bundle"),
    ],
)
def test_declared_provider_keeps_its_window_without_global_reads(
    tmp_path: Path, release_core: Path, bundle: str | None, pinned: bool | None, line: int | None
) -> None:
    digest = None
    if pinned is not None:
        digest = sha256((bundle or "").encode()).hexdigest() if pinned else "0" * 64
    files = provider_files(bundle, digest)
    files["src/a/a.js"] = "export const a = 1;\n"
    write_project(tmp_path, files)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, document = run("validate", "--root", str(tmp_path))
    frame = document["frame"]
    assert runtime_status(frame, "REQUIRES") == "UNKNOWN", frame
    cause = OPAQUE_WINDOW if line is None else UMD_WINDOW
    assert any(
        window["cause"] == cause and window["file"] == BUNDLE and window["line"] == line
        for windows in frame["windows"].values()
        for window in windows
    ), frame["collection_gaps"]


def test_missing_provider_keeps_its_window_alongside_a_recognized_provider(
    tmp_path: Path, release_core: Path
) -> None:
    missing = "node_modules/missing/bundle.js"
    files = provider_files(ACCEPTED_BUNDLE, sha256(ACCEPTED_BUNDLE.encode()).hexdigest())
    config = json.loads(files["tsconfig.json"])
    config["archkeel"]["scriptProviders"].insert(0, {"source": missing, "provenance": PROVENANCE})
    files["tsconfig.json"] = json.dumps(config)
    files["src/a/a.js"] = "export const a = 1;\n"
    write_project(tmp_path, files)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        _, document = run("validate", "--root", str(tmp_path))
    frame = document["frame"]
    assert runtime_status(frame, "REQUIRES") == "UNKNOWN", frame
    places = {
        (window["file"], window["line"])
        for windows in frame["windows"].values()
        for window in windows
    }
    assert (missing, None) in places and (BUNDLE, 8) in places, frame["collection_gaps"]
