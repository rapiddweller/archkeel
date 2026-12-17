"""The shell reads the open window count that the core publishes (#2741); it does not recount."""

from __future__ import annotations

import pytest

from archkeel.delivery.core_exit import rule_views
from archkeel.exchange.core_evidence import CoreError, Window, read_open_counts
from archkeel.exchange.core_frame import CoreFrame, Status, _RuleVerdict


def _window(key: str) -> Window:
    return Window(key, "cause", f"act on {key}", (), None, None)


def _publication(rule: str, total: int, open_count: int) -> list[dict[str, object]]:
    return [{"rule": rule, "windows": total, "open": open_count, "patterns": []}]


# The rule owns two open windows and reads one other window. The core counts the links first.
OWNED = {"R": (_window("own-1"), _window("own-2")), "S": (_window("linked"),)}
LINKS = {"R": ("linked",)}


def test_a_rule_with_links_and_owned_windows_shows_the_published_count() -> None:
    counts = read_open_counts(_publication("R", 1, 1) + _publication("S", 1, 1), OWNED, LINKS)
    frame = CoreFrame(
        {},
        "core",
        Status.UNKNOWN,
        "complete",
        {"R": _RuleVerdict("windows_accepted", Status.UNKNOWN)},
        {},
        {"R": "open"},
        {},
        (),
        (),
        windows=OWNED,
        window_links=LINKS,
        window_open=counts,
    )
    [row] = rule_views(frame)
    assert row["windows"] == 1
    assert row["reason"] == "act on linked"


@pytest.mark.parametrize(
    "published",
    [
        _publication("R", 2, 2) + _publication("S", 1, 1),  # owned count, not the link count
        _publication("R", 1, 2) + _publication("S", 1, 1),  # more open than linked
        _publication("R", 1, 0) + _publication("S", 1, 1),  # a linked open window shown as closed
        _publication("R", 1, 1) + _publication("S", 1, 0),  # an owned open window shown as closed
        _publication("R", 1, 1),  # a rule with windows is not published
        _publication("R", 1, 1) + _publication("S", 1, 1) + _publication("T", 0, 0),
        _publication("R", 1, 1) + _publication("R", 1, 1) + _publication("S", 1, 1),
    ],
)
def test_an_inconsistent_publication_is_rejected(published: list[dict[str, object]]) -> None:
    with pytest.raises(CoreError):
        read_open_counts(published, OWNED, LINKS)
