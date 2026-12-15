# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare two source references from the same Studio snapshot."""

from pathlib import Path

import pytest
from explorer_support import Browser
from studio_dataset import open_studio, publish, studio, topology


def _choose(page: Browser, pane: str, symbol: str) -> None:
    page.evaluate(f"{pane}.querySelector('summary').click()")
    page.evaluate(f"{pane}.querySelector('input').value = '{symbol}'")
    page.evaluate(f"{pane}.querySelector('form').requestSubmit()")
    result = f"{pane}.querySelector('li[data-result-id] button')"
    page.wait(f"{result} !== null", 5)
    page.evaluate(f"{result}.click()")


@pytest.mark.usefixtures("studio_assets")
def test_compare_keeps_context_and_refuses_changed_source(tmp_path: Path) -> None:
    data = topology([], 2, part=False)
    symbols = []
    data.update(locations={}, explorer=[{"language": "python", "symbols": symbols}])
    for i, (name, check) in enumerate(
        [("cart", ">"), ("orders", ">="), ("draft", ">="), ("quote", ">")]
    ):
        path = f"{name}.py"
        source = f"def shipping(total):\n    return total {check} 100\n"
        if name == "draft":
            source = "def shipping(total):\n    return orders.shipping(total)\n"
        (tmp_path / path).write_text(source + "# next line\n" * 36)
        data["modules"].append({"name": name, "component": f"flat-{i % 2}", "path": path})
        data["locations"][name] = {"path": path, "line": 1}
        symbols.append(
            {
                "id": name,
                "module": name,
                "kind": "function",
                "qualified_name": f"{name}.shipping",
                "evidence_ids": [name],
            }
        )
    data["locations"]["request"] = {"path": "draft.py", "line": 2}
    data["explorer"][0]["calls"] = [
        {
            "id": "request",
            "source_module": "draft",
            "source_definition_id": "draft",
            "target_definition_id": "orders",
            "status": "resolved",
            "expression": "orders.shipping(total)",
            "targets": ["orders.shipping"],
            "evidence_ids": ["request"],
        }
    ]
    snapshot = publish(tmp_path, data, verified=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.querySelector('#engineering-review').click()")
        page.evaluate("""document.querySelector('[data-review-tab="Compare"]').click()""")
        panes = "document.querySelectorAll('.source-compare-pane')"
        left, right = f"{panes}[0]", f"{panes}[1]"
        _choose(page, left, "cart.shipping")
        _choose(page, right, "orders.shipping")
        page.wait(f"{left}.querySelector('pre')?.textContent.includes('total > 100')", 5)
        page.wait(f"{right}.querySelector('pre')?.textContent.includes('total >= 100')", 5)
        page.wait(f"{left}.textContent.includes('flat-0')", 5)
        page.wait(f"{right}.textContent.includes('flat-1')", 5)
        page.evaluate(f"{right}.querySelector('.compare-calls summary').click()")
        for group in ("inspector-connections", "inspector-relation"):
            summary = f"{right}.querySelector('.{group} > summary')"
            page.wait(f"{summary} !== null", 5)
            page.evaluate(f"{summary}.click()")
        caller = (
            f"Array.from({right}.querySelectorAll('.compare-calls button'))"
            ".find(b => b.textContent.startsWith('Select '))"
        )
        page.wait(f"!!{caller}", 5)
        page.evaluate(f"{caller}.click()")
        page.wait(f"{right}.querySelector('.source h2')?.textContent === 'draft.py'", 5)
        page.wait(f"{right}.textContent.includes('flat-0')", 5)
        _choose(page, right, "quote.shipping")
        page.wait(f"{right}.querySelector('.source h2')?.textContent === 'quote.py'", 5)
        page.wait(f"{right}.textContent.includes('flat-1')", 5)
        assert page.evaluate(
            f"{right}.querySelector('pre').textContent === {left}.querySelector('pre').textContent"
        )
        _choose(page, right, "orders.shipping")
        page.wait(f"{right}.querySelector('.source h2')?.textContent === 'orders.py'", 5)
        (tmp_path / "quote.py").write_text("raise RuntimeError('changed')\n")
        _choose(page, right, "quote.shipping")
        page.wait(f"{right}.querySelector('[role=alert]')?.textContent.includes('source')", 5)
        assert not page.evaluate(f"{right}.querySelector('pre') !== null")
        assert page.evaluate(f"{left}.querySelector('pre').textContent.includes('total > 100')")
        call = f"JSON.parse({left}.querySelector('.source .mcp-copy button').title).arguments"
        first = page.evaluate(call)
        assert first["snapshot"] == snapshot.stem and first["start"] == 1
        page.evaluate(
            f"[...{left}.querySelectorAll('button')].find(b=>b.innerText==='Next lines').click()"
        )
        page.wait(f"{left}.querySelector('.source .mcp-copy button') !== null", 5)
        assert page.evaluate(call) == dict(first, start=first["limit"] + 1)
        assert page.evaluate(f"{right}.querySelector('.source .mcp-copy') === null")
