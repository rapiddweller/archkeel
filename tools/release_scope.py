# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind typed run-scope holds to the window inventory and UNKNOWN doors."""

from dataclasses import dataclass
from enum import StrEnum

from archkeel.cli.core_frame import RuleStatus
from tools.release_inputs import Object, array, digest, obj, optional_text, require, text
from tools.release_windows import WINDOW_INVENTORY_KIND, PairKey, TargetKind, WindowPair


class ScopeLink(StrEnum):
    WINDOW = "window"
    DOOR = "door"


class ScopeHoldKind(StrEnum):
    PAIR = "pair_gaps"
    ALLOWED_PAIR = "allowed_pair_gaps"
    SCOPED = "scoped_gaps"
    OTHER = "other"


@dataclass(frozen=True)
class ScopeEvidence:
    open_inventories: set[str]
    unmatched: list[tuple[str | None, str]]
    door_pairs: dict[PairKey, set[str]]


def _window_ids(frame: Object) -> dict[str, set[str]]:
    windows = obj(frame["windows"])
    require("window_inventory" in frame, "window inventory coverage is missing")
    coverage = obj(frame["window_inventory"])
    require(bool(windows) and coverage.keys() == windows.keys(), "window inventories differ")
    found = {}
    for id_, raw in windows.items():
        rows = array(raw)
        receipt = obj(coverage[id_])
        count = receipt["count"]
        require(receipt["complete"] is True, f"window inventory incomplete: {id_}")
        require(type(count) is int and count == len(rows), f"window count differs: {id_}")
        found[id_] = {text(obj(row)["id"]) for row in rows}
    return found


def read_scope(frame: Object, *, complete: bool | None = None) -> ScopeEvidence:
    """Account for each hold before a typed base door can make a pair known."""
    windows = _window_ids(frame)
    evidence = ScopeEvidence(set(), [], {})
    if "scope_holds" not in frame:
        return evidence
    receipts = obj(frame["scope_holds"])
    require(receipts.keys() == windows.keys(), "missing scope hold inventory")
    rules = obj(frame["rules"])
    part_rules = [set(rules)]
    if "system" in frame:
        system = obj(frame["system"])
        system_complete = system.get("scope_complete")
        require(type(system_complete) is bool, "missing system scope proof")
        complete = system_complete is True
        part_rules = [set(map(text, array(obj(part)["rules"]))) for part in array(system["parts"])]
    rules_by_inventory = {id_: part for part in part_rules for id_ in part & receipts.keys()}
    require(rules_by_inventory.keys() == receipts.keys(), "scope hold inventory has no part")
    for inventory, raw in receipts.items():
        receipt = obj(raw)
        require(receipt["complete"] is True, f"incomplete scope proof: {inventory}")
        holds = array(receipt["holds"])
        count = receipt["count"]
        require(type(count) is int and count == len(holds), f"incomplete scope holds: {inventory}")
        require(
            len({digest(hold) for hold in holds}) == len(holds),
            f"duplicate scope holds: {inventory}",
        )
        if holds:
            evidence.open_inventories.add(inventory)
        for raw_hold in holds:
            hold = obj(raw_hold)
            hold_kind = ScopeHoldKind(text(hold["kind"]))
            cause = text(hold["cause"])
            pair = hold.get("pair")
            endpoints = tuple(map(text, array(pair))) if pair is not None else ()
            if pair is not None or hold_kind in (ScopeHoldKind.PAIR, ScopeHoldKind.ALLOWED_PAIR):
                require(len(endpoints) == 2, "invalid scope hold pair")
            id_ = optional_text(hold.get("id"))
            raw_link = hold.get("link")
            if id_ and raw_link is not None and hold_kind is not ScopeHoldKind.OTHER:
                link = obj(raw_link)
                kind = ScopeLink(text(link["kind"]))
                rule = text(link["rule"])
                if kind is ScopeLink.WINDOW and rule == inventory and id_ in windows[inventory]:
                    continue
                if kind is ScopeLink.DOOR and rule in rules_by_inventory[inventory]:
                    door_kind, verdict = array(rules[rule])
                    if (
                        door_kind != WINDOW_INVENTORY_KIND
                        and RuleStatus(text(verdict)) is RuleStatus.UNKNOWN
                    ):
                        if id_ not in windows[inventory] and len(endpoints) == 2 and all(endpoints):
                            caller, target = endpoints
                            key = (inventory, WindowPair(caller, target, TargetKind.MODULE))
                            evidence.door_pairs.setdefault(key, set()).add(id_)
                        continue
            evidence.unmatched.append((" -> ".join(endpoints) if endpoints else id_, cause))
    if complete is not None:
        require(
            complete == (not evidence.open_inventories), "scope completeness differs from its holds"
        )
    return evidence
