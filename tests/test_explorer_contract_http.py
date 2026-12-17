# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio edits the Contract through the one Writer: real Core, real tree, HTTP binding.

Each POST is one typed edit with its base revision. The answer is the typed answer of the Writer
(the one that the command line and MCP show). Not claimed: authorization (the Writer writes draft
intent; the answer says `authorized: false`).
"""

# ruff: noqa: F811  (the fixture `repository` of the Writer tests is imported by name)
from __future__ import annotations

import json
import threading
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path

from test_cli_contract_edit import _files, repository  # noqa: F401  (the fixture)

from archkeel.explorer.http.server import _ExplorerServer


@contextmanager
def studio(root: Path, core: Path) -> Iterator[HTTPConnection]:
    server = _ExplorerServer(root / "none.sqlite3", root, 0, core=lambda: core)
    with server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            yield HTTPConnection("127.0.0.1", server.server_port, timeout=60)
        finally:
            server.shutdown()
            running.result(timeout=5)


def call(client: HTTPConnection, method: str, path: str, body: object = None) -> tuple[int, dict]:
    host = f"127.0.0.1:{client.port}"
    headers = {"Host": host}
    payload = None
    if body is not None:
        payload = json.dumps(body)
        headers |= {"Content-Type": "application/json", "Origin": f"http://{host}"}
    client.request(method, path, body=payload, headers=headers)
    answer = client.getresponse()
    return answer.status, json.loads(answer.read())


def edit(client: HTTPConnection, revision: str, change: dict) -> dict:
    status, answer = call(
        client, "POST", "/api/v1/contract/edit", {"expected_revision": revision, "edit": change}
    )
    assert status == 200, answer
    return answer


def test_a_read_gives_the_documents_and_the_revision_that_the_cli_reads(
    repository: Path, core_binary: Path
) -> None:
    from archkeel.exchange.core_contract import read_tree

    with studio(repository, core_binary) as client:
        status, tree = call(client, "GET", "/api/v1/contract")
    assert status == 200 and tree["revision"] == read_tree(repository, core_binary)["revision"]
    assert tree["authorized"] is False
    assert tree["documents"]["eval/.archkeel.json"]["id"] == "eval"


def test_an_edit_changes_one_file_and_the_next_read_shows_the_new_revision(
    repository: Path, core_binary: Path
) -> None:
    before = _files(repository)
    with studio(repository, core_binary) as client:
        _, tree = call(client, "GET", "/api/v1/contract")
        change = {"op": "add_responsibility", "component": "eval", "text": "Fold the results."}
        done = edit(client, tree["revision"], change)
        _, after = call(client, "GET", "/api/v1/contract")
    assert (done["outcome"], done["cause"], done["authorized"]) == ("applied", None, False)
    assert done["revision"] == after["revision"] != tree["revision"]
    assert "Fold the results." in after["documents"]["eval/.archkeel.json"]["responsibilities"]
    changed = {n for n, data in _files(repository).items() if data != before[n]}
    assert changed == {"eval/.archkeel.json"}


def test_two_edits_from_one_revision_apply_once_and_the_loser_sees_the_current_revision(
    repository: Path, core_binary: Path
) -> None:
    with studio(repository, core_binary) as client:
        _, tree = call(client, "GET", "/api/v1/contract")
    barrier = threading.Barrier(2)

    def send(text: str) -> dict:
        change = {"op": "add_responsibility", "component": "eval", "text": text}
        with studio(repository, core_binary) as other:
            barrier.wait()
            return edit(other, tree["revision"], change)

    with ThreadPoolExecutor(2) as pool:
        answers = list(pool.map(send, ["Writer one.", "Writer two."]))
    assert sorted(a["outcome"] for a in answers) == ["applied", "refused"], answers
    loser = next(a for a in answers if a["outcome"] == "refused")
    winner = next(a for a in answers if a["outcome"] == "applied")
    assert loser["cause"] == "stale" and loser["revision"] == winner["revision"]
    text = (repository / "eval/.archkeel.json").read_text(encoding="utf-8")
    assert text.count("Writer ") == 1


def test_a_refused_edit_names_its_cause_and_writes_nothing(
    repository: Path, core_binary: Path
) -> None:
    before = _files(repository)
    with studio(repository, core_binary) as client:
        _, tree = call(client, "GET", "/api/v1/contract")
        ghost = {"component": "eval", "rationale": "Ask.", "through": ["verdicts.ghost"]}
        invalid = edit(
            client, tree["revision"], {"op": "add_grant", "component": "app", "grant": ghost}
        )
        unsafe = edit(
            client,
            tree["revision"],
            {"op": "add_component", "directory": "../out", "id": "x", "responsibilities": []},
        )
        unknown = edit(client, tree["revision"], {"op": "set_forbidden", "component": "eval"})
    assert (invalid["outcome"], invalid["cause"]) == ("refused", "invalid") and invalid["message"]
    assert (unsafe["outcome"], unsafe["cause"]) == ("refused", "unsafe")
    assert unknown["outcome"] != "applied"
    assert _files(repository) == before


def test_a_foreign_origin_or_a_bad_body_is_refused_before_the_writer(
    repository: Path, core_binary: Path
) -> None:
    before = _files(repository)
    with studio(repository, core_binary) as client:
        host = f"127.0.0.1:{client.port}"
        body = json.dumps({"expected_revision": "x", "edit": {}})
        client.request(
            "POST",
            "/api/v1/contract/edit",
            body=body,
            headers={
                "Host": host,
                "Origin": "http://evil.example",
                "Content-Type": "application/json",
            },
        )
        assert client.getresponse().status == 403
        client.close()
        status, _ = call(client, "POST", "/api/v1/contract/edit", {"edit": {}})
        assert status == 400
    assert _files(repository) == before


def test_a_legacy_contract_is_refused_by_the_read_and_by_the_writer(
    tmp_path: Path, core_binary: Path
) -> None:
    """A marker-5 repository (the flat file) is not a v6 tree: Studio reads no revision from it
    and the Writer refuses the edit without changing a file."""
    root = tmp_path / "legacy"
    root.mkdir()
    (root / "archkeel.toml").write_text('[scan]\nlanguage = "rust"\nroots = ["."]\n', "utf-8")
    (root / "architecture-contract.json").write_text(
        json.dumps({"schema_version": "2.3.0", "components": [], "rules": []}), "utf-8"
    )
    before = _files(root)
    with studio(root, core_binary) as client:
        status, tree = call(client, "GET", "/api/v1/contract")
        edit_answer = edit(
            client,
            "none",
            {"op": "add_component", "directory": "a", "id": "a", "responsibilities": []},
        )
    assert status == 200 and tree["revision"] is None and tree["outcome"] == "could_not_run"
    assert edit_answer["outcome"] in {"refused", "could_not_run"}, edit_answer
    assert _files(root) == before
