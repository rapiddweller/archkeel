# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Ask the public who_calls tool through a real stdio connection and the actual Core."""

import asyncio
import json
from pathlib import Path

from mcp_support import client_for, python_project

from archkeel.explorer.records.pages import ANSWER_BYTES


def test_who_calls_answers_without_an_index(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "repo"
    python_project(root)
    (root / "src/app/use.py").write_text(
        "from .logic import calculate as find\n\n\ndef run():\n    find(1)\n", encoding="utf-8"
    )

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache", "--code") as client:
            found = (await client.call_tool("who_calls", {"name": "find"})).structured_content
            assert [(i["file"], i["line"], i["function"]) for i in found["items"]] == [
                ("src/app/use.py", 5, "run")
            ]
            assert found["untrusted"] is True and "do not prove" in found["notice"]
            refused = await client.call_tool("who_calls", {"name": "a.b"}, raise_on_error=False)
            assert refused.is_error and "bare function name" in refused.content[0].text

    asyncio.run(drive())


def test_pages_list_every_call_once_within_the_mcp_limit(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    python_project(root)
    name = f"src/app/{'é' * 100}.py"
    (root / name).write_text("wanted()\n" * 90, encoding="utf-8")

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache", "--code") as client:
            lines: list[int] = []
            cursor = ""
            while True:
                reply = await client.call_tool("who_calls", {"name": "wanted", "cursor": cursor})
                page = reply.structured_content
                assert len(json.dumps(page).encode()) <= ANSWER_BYTES
                assert page["total"] == 90 and page["returned"] == len(page["items"]) > 0
                lines += [item["line"] for item in page["items"]]
                cursor = page["next_cursor"]
                if cursor is None:
                    break
                # The pages come from one search: a later edit does not move a row.
                (root / name).write_text("wanted()\n", encoding="utf-8")
            assert lines == list(range(1, 91))

    asyncio.run(drive())
