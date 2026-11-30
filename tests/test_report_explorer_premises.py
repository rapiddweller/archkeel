# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Explorer names the external users that a PASS needs."""

import json
from pathlib import Path

from explorer_support import browser, serve, write_pages
from test_cli_native_python_imports import BASE, RULE, component, project


def test_the_explorer_names_the_result_and_no_observation(
    release_core: Path, tmp_path: Path
) -> None:
    users = {"app.client:launch", "app.client:serve"}
    rule = {
        **RULE,
        "id": "UNUSED",
        "kind": "unused_public",
        "source": "app.client",
        "external_users": [
            {
                "symbol": user,
                "consumer": "An installed command.",
                "rationale": "It calls this name.",
            }
            for user in sorted(users)
        ],
    }
    files = {**BASE, "src/app/client.py": "def launch():\n    pass\n\ndef serve():\n    pass\n"}
    root = project(tmp_path / "project", files, contract_rules=[rule])
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract.update(schema_version="3.16.0", components=[component("app", ["app"])])
    path.write_text(json.dumps(contract))

    output = tmp_path / "report"
    output.mkdir()
    write_pages(release_core, output, {"premises": (str(root), "archkeel.toml")})
    with serve(output) as site, browser(tmp_path / "profile") as page:
        page.open(f"{site}/premises.html")
        status = page.evaluate("document.querySelector('#flow .ak-run-status').textContent")
        assert status == "Result: PASS under 2 stated external users"
        premises = page.evaluate(
            "[...document.querySelectorAll('.rp-ev li')].find((row) => "
            "row.querySelector('.rp-code')?.textContent === 'UNUSED').textContent"
        )
        assert set(premises.removeprefix("UNUSED ").split(", ")) == users
        assert "bservation" not in page.evaluate("document.getElementById('flow').innerText")
