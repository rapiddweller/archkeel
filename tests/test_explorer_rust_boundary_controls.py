# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Four controls on the Rust boundary Core -> Eval through `decide_system`, as Studio shows them.

Rust. The record of `decide_system` is copied from the real scan of `native/`
(`archkeel studio --config native/archkeel.toml`, element `native.archkeel_eval.run.decide_system`).
No interface verdict and no call graph are published yet, so each control reads "no evidence".
"""

import copy
import hashlib
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import pytest
from explorer_support import browser
from studio_dataset import READY, _new_studio_store

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.records.locations import location_reference

pytestmark = pytest.mark.usefixtures("studio_assets")

PARAMETER_TYPE = "impl IntoIterator<Item = (Option<Conformity>, Option<Result<(), T>>)>"
UNPROVEN = {"binding": "unproven", "cause": "missing_compiler_evidence"}
# As published by the real scan: both types are named, and neither has compiler evidence.
DECIDE_SYSTEM: dict[str, Any] = {
    "id": "decide_system",
    "module": "native.archkeel_eval.run",
    "kind": "function",
    "qualified_name": "native.archkeel_eval.run.decide_system",
    "evidence_ids": ["E1"],
    "visibility_detail": {"basis": "declared", "kind": "public", "spelling": "pub"},
    "parameters": [
        {
            "annotation": PARAMETER_TYPE,
            "default": None,
            "default_known": True,
            "kind": "positional",
            "name": "parts",
            "shape": {"shape": "named", "text": PARAMETER_TYPE, "binding": UNPROVEN},
        }
    ],
    "signature_complete": True,
    "returns": "SystemOutcome<T>",
    "returns_shape": {"shape": "named", "text": "SystemOutcome<T>", "binding": UNPROVEN},
    "language": "rust",
}


def _publish(
    tmp_path: Path, schema: str, symbol: dict[str, Any], more: tuple[dict[str, Any], ...] = ()
) -> Path:
    source = tmp_path / "native/eval/src/run.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn decide_system() {}\n")
    snapshot = tmp_path / "rust.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET status='UNKNOWN', exit_code=3")
        for name in ("core", "eval"):
            body = {"languages": [], "language_unknown": True}
            if name == "eval":
                body["public"] = [symbol["qualified_name"]]
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system',?)",
                (f"component:{name}", name, json.dumps(body)),
            )
        path = "native/eval/src/run.rs"
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?)",
            (path, hashlib.sha256(source.read_bytes()).hexdigest()),
        )
        for loc, line in ((1, 1), (2, 229)):
            db.execute(
                "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,?)",
                (loc, location_reference(path, line), line),
            )
        module = "module:native.archkeel_eval.run"
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,source_loc_id,body) VALUES (?,?,"
            "'module','component:eval',?,1,?)",
            (
                module,
                "native.archkeel_eval.run",
                path,
                json.dumps({"component": "component:eval", "path": path}),
            ),
        )
        for item in (symbol, *more):
            body = {
                k: v
                for k, v in item.items()
                if k not in {"id", "kind", "qualified_name", "evidence_ids"}
            }
            body.update(fact_id=item["id"], display_name=item["qualified_name"].rsplit(".", 1)[-1])
            db.execute(
                "INSERT INTO element(id,name,kind,parent,language,fact_id,source_loc_id,"
                "body) VALUES (?,?,?,?,?,?,2,?)",
                (
                    f"definition:{item['id']}",
                    item["qualified_name"],
                    item["kind"],
                    module,
                    "rust",
                    item["id"],
                    json.dumps(body),
                ),
            )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,"
            "body) VALUES ('requires','component:core','component:eval','requires','declared',?)",
            (json.dumps({"through": [symbol["qualified_name"]], "resolution": "declared"}),),
        )
    return snapshot


def operation_inspector(
    tmp_path: Path,
    schema: str,
    symbol: dict[str, Any],
    *more: dict[str, Any],
    sections: tuple[str, ...] = (),
) -> str:
    """Open Core -> Eval -> module -> `decide_system` in Studio and return the Inspector text."""
    snapshot = _publish(tmp_path, schema, symbol, more)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                card = "document.querySelector('[data-id=\"%s\"] .ak-wb-card-button')"
                page.wait((card % "component:eval") + " !== null")
                page.evaluate((card % "component:eval") + ".focus()")
                page.press("Enter")
                module = (
                    'document.querySelector(\'[data-id="module:native.archkeel_eval.run"] '
                    ".ak-wb-card-button')"
                )
                page.wait(module + " !== null")
                page.evaluate(module + ".focus()")
                page.press("Enter")
                page.wait(
                    "document.querySelector('.ak-wb-card [aria-label$=\"function\"]') !== null"
                )
                page.evaluate(
                    "document.querySelector('.ak-wb-card [aria-label$=\"function\"]').click()"
                )
                page.wait(
                    "document.querySelector('#selection-details h2')?.textContent"
                    " === 'decide_system'"
                )
                if sections:
                    page.evaluate(
                        "[...document.querySelectorAll('#selection-details summary')]"
                        f".filter(s => {json.dumps(list(sections))}.includes(s.textContent.trim()))"
                        ".forEach(s => s.click())"
                    )
                    page.wait("new Promise(resolve => setTimeout(() => resolve(true), 1500))")
                text = page.evaluate("document.querySelector('#selection-details').innerText")
                return str(text)
        finally:
            server.shutdown()
            running.result(timeout=5)


def _with_evidence() -> list[dict[str, Any]]:
    """The same operation, as it reads when the compiler publishes the definition of both types."""
    symbol = copy.deepcopy(DECIDE_SYSTEM)
    defined = lambda name: {  # noqa: E731
        "binding": "defined",
        "target": name,
        "definition_id": name,
        "definition_element": f"definition:{name}",
    }
    symbol["parameters"][0]["shape"] = {
        "shape": "named",
        "text": "Parts",
        "binding": defined("Parts"),
    }
    symbol["parameters"][0]["annotation"] = "Parts"
    symbol["returns_shape"] = {
        "shape": "named",
        "text": "SystemOutcome<T>",
        "binding": defined("SystemOutcome"),
    }
    types = [
        {
            "id": name,
            "module": "native.archkeel_eval.run",
            "kind": "class",
            "qualified_name": f"native.archkeel_eval.run.{name}",
            "evidence_ids": ["E1"],
            "language": "rust",
        }
        for name in ("Parts", "SystemOutcome")
    ]
    return [symbol, *types]


def test_missing_compiler_evidence_is_shown_and_never_passed(
    tmp_path: Path, native_schema: str
) -> None:
    """Control 4, the real record: both types read `no compiler evidence`."""
    text = operation_inspector(tmp_path, native_schema, copy.deepcopy(DECIDE_SYSTEM))
    assert text.count("(no compiler evidence)") == 2, text
    assert "Signature complete: yes" in text
    assert "PASS" not in text.upper(), text


def test_valid_signature_links_its_types_and_still_claims_no_verdict(
    tmp_path: Path, native_schema: str
) -> None:
    """Control 1: with evidence the types read as links; Studio still gives no verdict."""
    text = operation_inspector(tmp_path, native_schema, *_with_evidence())
    assert "no compiler evidence" not in text, text
    assert "Return: SystemOutcome<T>" in text and "parts: Parts" in text
    assert "PASS" not in text.upper(), text


def test_unauthorized_access_reads_unknown_while_no_call_graph_is_published(
    tmp_path: Path, native_schema: str
) -> None:
    """Control 2: nothing says who calls `decide_system`, so an unauthorized caller cannot show."""
    text = operation_inspector(
        tmp_path, native_schema, copy.deepcopy(DECIDE_SYSTEM), sections=("Observed calls",)
    )
    assert "Unknown: Rust call resolution covers direct calls to local functions only." in text, (
        text
    )
    assert "authorized" not in text.lower() and "PASS" not in text.upper(), text


def test_signature_drift_cannot_show_while_only_the_measured_signature_exists(
    tmp_path: Path,
    native_schema: str,
) -> None:
    """Control 3: only the measured signature shows. It claims neither a match nor a drift."""
    text = operation_inspector(tmp_path, native_schema, copy.deepcopy(DECIDE_SYSTEM))
    assert f"parts: {PARAMETER_TYPE}" in text and "Return: SystemOutcome<T>" in text
    for claim in ("matches", "drift", "conforms", "declared signature", "PASS"):
        assert claim.lower() not in text.lower(), (claim, text)
