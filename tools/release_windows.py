# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind release windows to ordered pairs and compare their state across revisions."""

from collections import defaultdict
from dataclasses import dataclass
from enum import StrEnum
from hashlib import sha256
from typing import TypeAlias

from tools.release_inputs import Object, array, obj, optional_text, text
from tools.release_window_moves import MoveEvidence, WindowKey

SOURCE_RESOLUTION = "source_resolution_gap"
TYPESCRIPT = "typescript"
WINDOW_INVENTORY_KIND = "windows_accepted"


class Diagnosis(StrEnum):
    MISSING_CALL_EVIDENCE = "missing_call_evidence"
    RUNTIME_SELECTION = "runtime_selection"
    BUILD_EFFECT = "build_effect"
    UNCHECKED_FIRST_HOP = "unchecked_first_hop"


class WindowState(StrEnum):
    OPEN = "open"
    APPROVED = "approved"
    NO_EFFECT = "no_effect"


class TargetKind(StrEnum):
    MODULE = "module"
    SCRIPT_FILE = "script_file"


@dataclass(frozen=True)
class WindowPair:
    caller: str
    target: str
    target_kind: TargetKind


PairKey: TypeAlias = tuple[str, WindowPair]


@dataclass(frozen=True)
class Window:
    inventory: str
    id: str
    state: WindowState
    cause: str
    diagnosis: Diagnosis | None
    file: str | None
    line: int | None
    rules: tuple[str, ...]
    action: str
    content_digest: str
    pair: WindowPair | None = None


@dataclass(frozen=True)
class WindowChange:
    before: Window
    after: Window
    evidence: MoveEvidence | None = None


@dataclass(frozen=True)
class PairChange:
    inventory: str
    pair: WindowPair
    old_ids: tuple[str, ...]
    new_id: str


@dataclass(frozen=True)
class PairChanges:
    changed_on_open_pair: tuple[PairChange, ...] = ()
    changed_on_closed_pair: tuple[PairChange, ...] = ()
    door_hold_became_window: tuple[PairChange, ...] = ()

    def all(self) -> tuple[PairChange, ...]:
        return (
            self.changed_on_open_pair + self.changed_on_closed_pair + self.door_hold_became_window
        )


class PairEvidence:
    """Read the complete collection, since the display explanation can omit a witness."""

    def __init__(self, frame: Object) -> None:
        self._locations = obj(frame.get("locations", {}))
        self._scripts: dict[str, set[str]] = defaultdict(set)
        for raw in array(obj(frame.get("topology", {})).get("modules", [])):
            module = obj(raw)
            if module.get("language") == TYPESCRIPT:
                self._scripts[text(module["path"])].add(text(module["name"]))
        self._gaps: dict[tuple[str, tuple[str, ...]], list[Object]] = defaultdict(list)
        for raw in array(frame.get("collection_gaps", [])):
            gap = obj(raw)
            subjects = array(gap["subjects"])
            evidence = tuple(map(text, array(gap["evidence"])))
            if len(subjects) != 1 or not evidence:
                continue
            # The collector hashes the first citation, before it appends other citations.
            identity = "\x1f".join((text(gap["reason"]), evidence[0], text(subjects[0])))
            id_ = "UNKNOWN-" + sha256(identity.encode()).hexdigest()[:16]
            self._gaps[id_, evidence].append(gap)

    def pair(self, row: Object, id_: str, typescript: bool) -> WindowPair | None:
        evidence = tuple(map(text, array(row["evidence"])))
        gaps = self._gaps.get((id_, evidence), [])
        if len(gaps) != 1:
            return None
        gap = gaps[0]
        [subject] = array(gap["subjects"])
        caller = text(subject)
        if "rust_dispatch" in gap:
            dispatch = obj(gap["rust_dispatch"])
            if dispatch["source"] == caller:
                return WindowPair(caller, text(dispatch["target"]), TargetKind.MODULE)
            return None
        if not (typescript and gap["kind"] == SOURCE_RESOLUTION and len(evidence) == 2):
            return None
        use, writer = (obj(self._locations.get(key, {})) for key in evidence)
        read_path = optional_text(use.get("path"))
        write_path = optional_text(writer.get("path"))
        # A cited writer file is a script endpoint. The caller must own the first citation.
        if (
            read_path is not None
            and caller in self._scripts.get(read_path, set())
            and write_path is not None
            and write_path != read_path
            and row.get("file") == write_path
            and row.get("line") == writer.get("line")
        ):
            writers = self._scripts.get(write_path, set())
            if not writers:
                return WindowPair(caller, write_path, TargetKind.SCRIPT_FILE)
            if len(writers) == 1:
                return WindowPair(caller, next(iter(writers)), TargetKind.MODULE)
        return None


def new_identity(window: Window, old: Window | None) -> bool:
    return (
        old is None
        or old.pair != window.pair
        or (old.state != WindowState.OPEN and window.state == WindowState.OPEN)
    )


def compare_pairs(
    base: dict[WindowKey, Window],
    new: dict[WindowKey, Window],
    door_pairs: dict[PairKey, set[str]],
) -> PairChanges:
    """Remove only windows whose directed pair already has an adequate base state."""
    known: dict[PairKey, list[Window]] = defaultdict(list)
    for window in base.values():
        if window.pair is not None:
            known[window.inventory, window.pair].append(window)
    open_changes = []
    closed_changes = []
    door_changes = []
    for key, window in sorted(new.items()):
        if window.pair is None:
            continue
        pair_key = (window.inventory, window.pair)
        old = known.get(pair_key, [])
        open_ids = sorted(row.id for row in old if row.state == WindowState.OPEN)
        closed_ids = sorted(row.id for row in old if row.state == window.state)
        if open_ids:
            open_changes.append(
                PairChange(window.inventory, window.pair, tuple(open_ids), window.id)
            )
        elif hold_ids := door_pairs.get(pair_key):
            door_changes.append(
                PairChange(window.inventory, window.pair, tuple(sorted(hold_ids)), window.id)
            )
        elif closed_ids and window.state != WindowState.OPEN:
            closed_changes.append(
                PairChange(window.inventory, window.pair, tuple(closed_ids), window.id)
            )
        else:
            continue
        del new[key]
    return PairChanges(tuple(open_changes), tuple(closed_changes), tuple(door_changes))
