# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Explorer of a written report, driven in a headless Chrome (Wave 2 of #1451, E6).

Each test loads a real page of this repository over a local server, acts as a user (a key, a
click, Back) and reads the state of the Explorer, its URL and the browser history.
"""

import json
from collections.abc import Iterator
from pathlib import Path
from urllib.request import urlopen

import pytest
from core_support import ROOT
from explorer_support import Browser, browser, serve, write_pages
from test_collector_false_pass_ts_outside_script import _page_contract
from ts_validate import _validate

SYSTEM = "docs/architecture/architecture-system.json"
PAGES: dict[str, tuple[str | None, str, *tuple[str, ...]]] = {
    "system": (None, SYSTEM),
    "part": (
        None,
        "docs/architecture/shell.toml",
        "--part-of",
        SYSTEM,
        "--system-href",
        "system.html",
    ),
}


@pytest.fixture(scope="module")
def site(release_core: Path, tmp_path_factory: pytest.TempPathFactory) -> Iterator[str]:
    """The base URL of a local server with the written pages."""
    folder = tmp_path_factory.mktemp("site")
    write_pages(release_core, folder, PAGES)
    with serve(folder) as base:
        yield base


@pytest.fixture(scope="module")
def page(tmp_path_factory: pytest.TempPathFactory) -> Iterator[Browser]:
    with browser(tmp_path_factory.mktemp("profile")) as driven:
        yield driven


def test_toolbar_controls_precede_the_canvas_in_tab_order(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    assert page.evaluate("""(() => {
      const canvas = document.querySelector('#flow .flow-canvas');
      const controls = document.querySelectorAll(
        '#flow .ak-top-left button, #flow .ak-top-center button, #flow .ak-top-right button,'
        + ' #flow .ak-rail button'
      );
      return controls.length > 0 && [...controls].every((control) =>
        control.compareDocumentPosition(canvas) & Node.DOCUMENT_POSITION_FOLLOWING);
    })()""")


def test_back_leaves_each_opened_level_in_turn(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    page.evaluate("ArchkeelFlow.openComponent('PART:shell')")
    page.settle()
    page.evaluate("ArchkeelFlow.openComponent('LAYER:PART:shell:process')")
    page.settle()
    assert page.state()["scope"] == "LAYER:PART:shell:process"
    page.evaluate("history.back()")
    page.settle()
    assert page.state()["scope"] == "PART:shell"
    page.evaluate("history.back()")
    page.settle()
    assert page.state()["scope"] is None


def test_a_deep_link_opens_its_level_with_its_selection(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html?scope=PART%3Ashell&selected=LAYER%3APART%3Ashell%3Aprocess")
    state = page.state()
    assert (state["scope"], state["selection"]) == ("PART:shell", "LAYER:PART:shell:process")


def test_selection_opens_details_and_drilling_closes_them(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    page.evaluate("document.querySelector('#flow [data-uml-id=\"PART:shell\"]').focus()")
    page.press(" ")
    assert (page.state()["selection"], page.state()["details"]) == ("PART:shell", True)
    page.evaluate("ArchkeelFlow.dispatch({type: 'openLevel', id: 'PART:shell'})")
    page.settle()
    assert (page.state()["scope"], page.state()["details"]) == ("PART:shell", False)


def test_emitted_report_binds_flow_fragments_and_runs_in_browser(
    site: str, page: Browser, release_core: Path, tmp_path: Path
) -> None:
    page.open(f"{site}/system.html")
    page.evaluate("document.querySelector('#flow [data-uml-id=\"PART:shell\"]').focus()")
    page.press(" ")
    assert (page.state()["selection"], page.state()["details"]) == ("PART:shell", True)

    with urlopen(f"{site}/system.html") as response:  # noqa: S310 - the local fixture server
        emitted = response.read().decode("utf-8")
    manifest_path = "native/report/assets/explorer/flow.assembly.json"
    manifest = json.loads((ROOT / manifest_path).read_text())
    page_path = "native/report/assets/explorer/report.html"
    sources = [*manifest["parts"], manifest["artifact"], manifest_path]
    files = {path: (ROOT / path).read_text() for path in sources}
    files.update(
        {
            page_path: emitted,
            "architecture-contract.json": json.dumps(_page_contract(premise=True)),
            "tsconfig.json": json.dumps(
                {"compilerOptions": {"allowJs": True}, "files": manifest["parts"]}
            ),
            "archkeel.toml": (
                '[scan]\nlanguage = "typescript"\n'
                'roots = ["native/report/assets/explorer"]\nnamespace = "app"\n'
                'contract = "architecture-contract.json"\ntsconfig = "tsconfig.json"\n'
                f'assembly_manifest = "{manifest_path}"\nassembly_page = "{page_path}"\n'
            ),
        }
    )
    frame = _validate(tmp_path, release_core, files)["frame"]
    context = json.dumps(frame)
    assert "The declared assembly context is incomplete" not in context, frame
    assert "Runtime dispatch coverage for the assembled context is incomplete" in context, frame
    assert frame["window_inventory"]["WINDOWS-ACCEPTED"]["complete"] is False, frame
    windows = frame.get("windows", {}).get("WINDOWS-ACCEPTED", [])
    locations = [
        frame["locations"][evidence]
        for window in windows
        for evidence in window["evidence"]
        if evidence in frame["locations"]
    ]
    start = "native/report/assets/explorer/flow/start.js"
    state = "native/report/assets/explorer/flow/state.js"
    global_line = next(
        i for i, line in enumerate(files[start].splitlines(), 1) if "window.ArchkeelFlow =" in line
    )
    local_line = next(
        i
        for i, line in enumerate(files[state].splitlines(), 1)
        if 'historyMode = "replace";' in line
    )
    assert any(
        (window.get("runtime_site") or {}).get("path") == start
        and any(
            frame["locations"].get(evidence, {}).get("line") == global_line
            and frame["locations"].get(evidence, {}).get("path") == start
            for evidence in window["evidence"]
        )
        for window in windows
    ), frame
    assert not any(row["path"] == state and row["line"] == local_line for row in locations), frame


def first_module(page: Browser) -> str:
    """The id of the first module. It is a JSON key of part and name, not a plain name."""
    return page.evaluate("ArchkeelFlow.state().scene.nodes.find((n) => n.kind === 'module').id")


def first_module_record(page: Browser) -> dict[str, str]:
    """The name, the path and the owning component of the first module, as the page holds them."""
    return page.evaluate(
        "(() => { const m = ArchkeelFlow.state().scene.nodes"
        ".find((n) => n.kind === 'module').module;"
        " return { name: m.name, path: m.path, component: m.component_id }; })()"
    )


def test_enter_on_a_module_selects_it_on_this_page(site: str, page: Browser) -> None:
    # #1471: Enter went to architecture.detail.html, which no run writes.
    page.open(f"{site}/system.html?scope=SHELL-ARGUMENTS")
    module = first_module(page)
    # The id holds quotes and brackets, so match the attribute value in the page, not in a selector.
    page.evaluate(
        "[...document.querySelectorAll('#flow [data-uml-id]')]"
        f".find((node) => node.dataset.umlId === {json.dumps(module)}).focus()"
    )
    page.press("Enter")
    page.settle()
    state = page.state()
    assert page.evaluate("location.pathname") == "/system.html"
    assert (state["scope"], state["selection"], state["details"]) == (
        "SHELL-ARGUMENTS",
        module,
        True,
    )
    assert "Enter opens direct definitions" not in page.evaluate(
        "document.querySelector('#flow .flow-legend').textContent"
    )


@pytest.mark.parametrize(("field", "other"), [("name", "path"), ("path", "name")])
def test_a_module_found_by_search_opens_at_its_level(
    site: str, page: Browser, field: str, other: str
) -> None:
    # #1471: the search result of a module went to architecture.detail.html.
    page.open(f"{site}/system.html?scope=SHELL-ARGUMENTS")
    module = first_module(page)
    record = first_module_record(page)
    query = record[field]
    # Each index is tested alone: the query occurs in one field and not in the other.
    assert query.lower() not in record[other].lower(), (field, record)
    page.open(f"{site}/system.html")
    page.evaluate(
        "(() => { document.querySelector('#flow .ak-search-btn').click();"
        " const input = document.querySelector('#flow .ak-palette input');"
        f" input.value = {json.dumps(query)}; input.dispatchEvent(new Event('input')); }})()"
    )
    page.wait(
        "document.querySelector('#flow .ak-result[aria-selected=\"true\"] .ak-sub')"
        "?.textContent.length > 0"
    )
    page.evaluate(
        "document.querySelector('#flow .ak-palette input')"
        ".dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))"
    )
    page.settle()
    state = page.state()
    assert page.evaluate("location.pathname") == "/system.html"
    assert state["selection"] == module
    # The scope is the component that owns the module.
    assert state["scope"] == record["component"] == "SHELL-ARGUMENTS"


def click(page: Browser, selector: str) -> None:
    page.evaluate(f"document.querySelector({selector!r}).click()")
    page.settle()


def test_a_view_button_switches_the_view_and_keeps_the_level(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html?scope=PART%3Ashell")
    click(page, '#flow [data-flow-view="target"]')
    state = page.state()
    assert (state["view"], state["scope"]) == ("target", "PART:shell")
    assert "view=target" in state["search"]


def test_the_details_button_opens_and_closes_the_fact_sheet(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    for expanded in (False, True):
        assert page.state()["details"] is expanded
        node = page.send(
            "Runtime.evaluate", expression="document.querySelector('#flow .flow-details-toggle')"
        )["result"]["objectId"]
        button = page.send("Accessibility.queryAXTree", objectId=node)["nodes"][0]
        assert button["name"]["value"] == "Details"
        state = next(prop for prop in button["properties"] if prop["name"] == "expanded")
        assert state["value"]["value"] is expanded
        click(page, "#flow .flow-details-toggle")
    assert page.state()["details"] is False


def test_a_crumb_goes_up_to_its_level(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html?scope=LAYER%3APART%3Ashell%3Aprocess")
    click(page, '#flow .flow-breadcrumb [data-atlas-depth="1"]')
    assert page.state()["scope"] == "PART:shell"


def test_a_perspective_choice_is_kept_in_the_url(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    page.evaluate(
        "[...document.querySelectorAll('#flow .ak-bottom-center button')]"
        ".find((b) => b.textContent === 'Layer').click()"
    )
    assert "perspective=layer" in page.evaluate("location.search")
    assert (
        page.evaluate(
            "document.querySelector('#flow .ak-bottom-center [aria-pressed=\"true\"]').textContent"
        )
        == "Layer"
    )


def select(page: Browser, box: str) -> None:
    page.evaluate(
        f"document.querySelector('#flow [data-uml-id=\"{box}\"]')"
        ".dispatchEvent(new MouseEvent('click', { bubbles: true }))"
    )
    page.settle()


def test_back_after_selections_goes_back_one_level(site: str, page: Browser) -> None:
    # AD-734: a selection replaces the history entry; only a navigation adds one.
    page.open(f"{site}/system.html")
    page.evaluate("ArchkeelFlow.dispatch({ type: 'openLevel', id: 'PART:shell' })")
    page.settle()
    select(page, "LAYER:PART:shell:process")
    select(page, "LAYER:PART:shell:entry")
    page.evaluate("history.back()")
    page.settle()
    assert page.state()["scope"] is None


def test_back_after_a_view_switch_returns_to_the_view(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html?scope=PART%3Ashell")
    click(page, '#flow [data-flow-view="diff"]')
    page.evaluate("history.back()")
    page.settle()
    assert (page.state()["view"], page.state()["scope"]) == ("diagram", "PART:shell")


def test_back_restores_the_drawer_of_the_entry(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    click(page, '#flow .ak-rail [data-drawer="objects"]')
    page.evaluate("ArchkeelFlow.dispatch({ type: 'openLevel', id: 'PART:shell' })")
    page.settle()
    click(page, '#flow .ak-rail [data-drawer="objects"]')
    assert page.state()["drawer"] is None
    page.evaluate("history.back()")
    page.settle()
    state = page.state()
    assert (state["scope"], state["drawer"]) == (None, "objects")
    assert page.evaluate("!!document.querySelector('#flow .ak-drawer[aria-label=\"objects\"]')")


def theme(page: Browser) -> list[object]:
    """The theme of the page, the pressed header button, and the URL."""
    return page.evaluate(
        "[document.documentElement.dataset.theme,"
        " document.querySelector('[data-ak-theme][aria-pressed=\"true\"]')?.dataset.akTheme,"
        " location.search.includes('theme=')]"
    )


def test_back_keeps_the_theme_that_the_user_chose(site: str, page: Browser) -> None:
    # E2: the header owns the theme; Back set the theme of the old URL again.
    page.color_scheme("dark")
    page.open(f"{site}/system.html")
    page.evaluate("localStorage.removeItem('archkeel-theme')")
    page.open(f"{site}/system.html")
    click(page, '[data-ak-theme="light"]')
    page.evaluate("ArchkeelFlow.dispatch({ type: 'openLevel', id: 'PART:shell' })")
    page.settle()
    page.evaluate("history.back()")
    page.settle()
    assert theme(page) == ["light", "light", False]


def test_a_chosen_theme_stays_after_a_reload_and_adds_no_entry(site: str, page: Browser) -> None:
    page.color_scheme("dark")
    page.open(f"{site}/system.html")
    page.evaluate("localStorage.removeItem('archkeel-theme')")
    page.open(f"{site}/system.html")
    entries = page.evaluate("history.length")
    click(page, '[data-ak-theme="light"]')
    assert page.evaluate("history.length") == entries
    page.open(page.evaluate("location.href"))
    assert theme(page) == ["light", "light", False]
    assert page.state()["theme"] == "light"


def test_a_theme_action_goes_through_the_owner_of_the_theme(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    page.evaluate("ArchkeelFlow.dispatch({ type: 'setTheme', theme: 'dark' })")
    assert theme(page) == ["dark", "dark", False]
    assert page.evaluate("localStorage.getItem('archkeel-theme')") == "dark"


CRUMBS = """(() => {
  const bar = document.querySelector('#flow .flow-breadcrumb'), box = bar.getBoundingClientRect();
  return [...bar.querySelectorAll('button')].map((crumb) => {
    const own = crumb.getBoundingClientRect();
    return { text: crumb.textContent, title: crumb.title,
      current: crumb.getAttribute('aria-current'),
      whole: crumb.scrollWidth <= crumb.clientWidth + 1 && own.left >= box.left - 1
        && own.right <= box.right + 1 };
  });
})()"""


def test_alt_arrow_up_goes_up_one_level_from_the_current_crumb(site: str, page: Browser) -> None:
    # E3: up is derived from the path; the current crumb says so.
    page.open(f"{site}/system.html?scope=LAYER%3APART%3Ashell%3Aprocess")
    crumbs = page.evaluate(CRUMBS)
    assert [crumb["current"] for crumb in crumbs] == [None, None, "page"]
    page.press("ArrowUp", code="ArrowUp", modifiers=1)
    page.settle()
    state = page.state()
    assert (state["scope"], state["selection"]) == ("PART:shell", "LAYER:PART:shell:process")
    page.evaluate("history.back()")
    page.settle()
    assert page.state()["scope"] == "LAYER:PART:shell:process"


def test_fullscreen_and_the_current_view_key_keep_the_selection(site: str, page: Browser) -> None:
    # E3: a relayout is not a view change; it kept the box but dropped the selected module.
    page.open(f"{site}/system.html?scope=SHELL-ARGUMENTS")
    module = first_module(page)
    page.evaluate(f"ArchkeelFlow.dispatch({{ type: 'select', id: {module!r} }})")
    entries = page.evaluate("history.length")
    click(page, "#flow .flow-fullscreen")
    page.settle()
    assert page.state()["module"] == module
    page.press("1")
    page.settle()
    click(page, "#flow .flow-fullscreen")
    state = page.state()
    assert (state["module"], state["selection"]) == (module, module)
    assert page.evaluate("history.length") == entries


def test_a_route_notice_opens_details_through_the_state(site: str, page: Browser) -> None:
    page.send("Page.navigate", url=f"{site}/system.html?scope=NOPE")
    page.wait("document.getElementById('flow')?.dataset.layoutState === 'ready'")
    state = page.state()
    assert state["notice"] and state["details"] is True
    assert page.evaluate("!document.querySelector('#flow .flow-inspector').hidden")


def test_the_root_of_a_part_names_its_system_and_links_up(site: str, page: Browser) -> None:
    # E4: the page of a part reads "<part> of <system>"; the system is a link to its page.
    page.open(f"{site}/part.html")
    crumb = page.evaluate("document.querySelector('#flow .flow-breadcrumb').textContent")
    assert crumb == "Python shell of ArchKeel"
    page.evaluate("document.querySelector('#flow .flow-breadcrumb a').click()")
    page.wait("location.pathname === '/system.html'")
    page.settle()
    assert (
        page.evaluate("document.querySelector('#flow .flow-breadcrumb').textContent") == "ArchKeel"
    )
