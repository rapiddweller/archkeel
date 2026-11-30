# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare release claims from two live core frames of one Git repository."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable
from dataclasses import asdict, dataclass
from enum import StrEnum
from pathlib import Path
from typing import TypeAlias

from archkeel.cli.core_binding import parse_scan_toml
from tools.release_claims import Claim, ClaimKey, approval_links, claims, expanded_fields
from tools.release_inputs import (
    Object,
    array,
    bound_file,
    committed_file,
    digest,
    git,
    loads,
    obj,
    optional_text,
    repository_file,
    require,
    revision,
    text,
)
from tools.release_scope import read_scope
from tools.release_window_moves import WindowKey, proven_moves
from tools.release_windows import (
    TYPESCRIPT,
    WINDOW_INVENTORY_KIND,
    Diagnosis,
    PairChanges,
    PairEvidence,
    Window,
    WindowChange,
    WindowState,
    compare_pairs,
    new_identity,
)

Capture: TypeAlias = Callable[[Path, str], object]
BUILT_IN_RULES = {
    "FIXED-RUNTIME-LOAD": "fixed_runtime_load",
    "WINDOWS-ACCEPTED": WINDOW_INVENTORY_KIND,
}


class Change(StrEnum):
    ADDED = "added"
    REMOVED = "removed"
    CHANGED = "changed"


class Status(StrEnum):
    PASS = "PASS"
    FAIL = "FAIL"
    UNKNOWN = "UNKNOWN"
    DECLARATION = "DECLARATION"


@dataclass(frozen=True)
class ClaimChange:
    part: str
    id: str
    change: Change
    before: Claim | None
    after: Claim | None
    expanded_fields: tuple[str, ...]


@dataclass(frozen=True)
class Rule:
    kind: str
    status: Status
    definition: str | None
    premises: str


@dataclass(frozen=True)
class RuleChange:
    id: str
    before: Rule | None
    after: Rule | None


@dataclass(frozen=True)
class Comparison:
    base: str
    candidate: str
    claims: tuple[ClaimChange, ...]
    new_windows: tuple[Window, ...]
    removed_windows: tuple[Window, ...]
    moved_windows: tuple[WindowChange, ...]
    changed_windows: tuple[WindowChange, ...]
    rules: tuple[RuleChange, ...]
    affected_rules: tuple[str, ...]
    base_digest: str
    candidate_digest: str
    engine: str
    base_contracts: dict[str, str]
    candidate_contracts: dict[str, str]
    pair_changes: PairChanges = PairChanges()

    def window_pair_report(self) -> Object:
        return {
            **asdict(self.pair_changes),
            "new_pairs_without_rule_effect": [
                asdict(window)
                for window in self.new_windows
                if window.state == WindowState.NO_EFFECT
            ],
        }

    def summary(self) -> str:
        counts = {change: sum(row.change == change for row in self.claims) for change in Change}
        expansions = sum(bool(row.expanded_fields) for row in self.claims)
        return (
            f"{self.base[:12]} -> {self.candidate[:12]}: "
            f"claims +{counts[Change.ADDED]} -{counts[Change.REMOVED]} "
            f"changed {counts[Change.CHANGED]} ({expansions} with expanded fields); "
            f"windows +{len(self.new_windows)} "
            f"-{len(self.removed_windows)} moved {len(self.moved_windows)} "
            f"changed {len(self.changed_windows)}; "
            f"window IDs changed on open pairs {len(self.pair_changes.changed_on_open_pair)}, "
            f"on closed pairs {len(self.pair_changes.changed_on_closed_pair)}; "
            f"door hold became window {len(self.pair_changes.door_hold_became_window)}; "
            f"rules changed {len(self.rules)}, affected {len(self.affected_rules)}"
        )


@dataclass(frozen=True)
class Part:
    id: str
    configuration: str
    contract: str
    scan: Object
    rules: tuple[str, ...]

    @property
    def inventory(self) -> str:
        return "WINDOWS-ACCEPTED" if not self.id else f"WINDOWS-ACCEPTED/{self.id}"

    def identity(self) -> tuple[str, str, str, Object]:
        return self.id, self.configuration, self.contract, self.scan


def _part(root: Path, name: str, id_: str, rules: tuple[str, ...]) -> Part:
    scan = obj(parse_scan_toml(committed_file(root, name))["scan"])
    return Part(id_, name, text(scan["contract"]), scan, rules)


def _parts(root: Path, config: str, frame: Object, files: Object) -> tuple[Part, ...]:
    rules = obj(frame["rules"])
    if "system" not in frame:
        return (_part(root, config, "", tuple(rules)),)
    system = obj(frame["system"])
    require(system["document"] == config, "wrong system document")
    declared = obj(loads(bound_file(root, files, config).decode()))
    require(declared["kind"] == "system" and not declared["rules"], "unsupported system contract")
    found = []
    for raw, reported in zip(array(declared["parts"]), array(system["parts"]), strict=True):
        part, row = obj(raw), obj(reported)
        require((part["id"], part["config"]) == (row["id"], row["config"]), "wrong system part")
        found.append(
            _part(
                root, text(part["config"]), text(part["id"]), tuple(map(text, array(row["rules"])))
            )
        )
    names = [name for part in found for name in part.rules]
    require(len(names) == len(set(names)) and set(names) == set(rules), "system rule rows differ")
    return tuple(sorted(found, key=lambda part: part.id))


def _windows(frame: Object, parts: tuple[Part, ...]) -> dict[WindowKey, Window]:
    inventories = obj(frame["windows"])
    require(set(inventories) == {part.inventory for part in parts}, "window inventory differs")
    links: dict[str, set[str]] = defaultdict(set)
    for rule, raw in obj(frame.get("rule_windows", {})).items():
        link = obj(raw)
        ids = list(map(text, array(link["ids"])))
        require(link["count"] == len(ids), f"incomplete window links for {rule}")
        for id_ in ids:
            links[id_].add(rule)
    holds = obj(obj(frame.get("explain", {})).get("holds", {}))
    for raw in array(holds.get("gaps", [])):
        held = obj(raw)
        links[text(held["id"])].update(map(text, array(held["rules"])))
    locations = obj(frame.get("locations", {}))
    approvals = approval_links(frame)
    pairs = PairEvidence(frame)
    found = {}
    for part in parts:
        inventory = part.inventory
        rows = inventories[inventory]
        part_rules = set(part.rules)
        for raw in array(rows):
            row = obj(raw)
            id_ = text(row["id"])
            require((inventory, id_) not in found, f"duplicate window: {id_}")
            state = WindowState.OPEN
            affected = links[id_] | set(obj(row.get("no_effect", {})))
            if "approval" in row:
                state = WindowState.APPROVED
                approval = obj(row["approval"])
                pattern = optional_text(approval.get("pattern_id"))
                affected |= approvals.get((text(approval["premise_id"]), pattern), set())
            if "no_effect" in row:
                require(state == WindowState.OPEN, f"conflicting window decisions: {id_}")
                state = WindowState.NO_EFFECT
            wire_diagnosis = optional_text(row.get("diagnosis"))
            diagnosis = None if wire_diagnosis is None else Diagnosis(wire_diagnosis)
            require(state != WindowState.OPEN or diagnosis is not None, f"missing diagnosis: {id_}")
            place: Object = next(
                (
                    obj(locations[key])
                    for key in map(text, array(row["evidence"]))
                    if key in locations
                ),
                {},
            )
            file = optional_text(row.get("file")) or optional_text(place.get("path"))
            line = row.get("line") or place.get("line")
            rules = (affected & part_rules) | {inventory}
            found[inventory, id_] = Window(
                inventory,
                id_,
                state,
                text(row["cause"]),
                diagnosis,
                file,
                line if type(line) is int else None,
                tuple(sorted(rules)),
                text(row["action"]),
                digest({key: value for key, value in row.items() if key != "evidence"}),
                pairs.pair(row, id_, part.scan.get("language") == TYPESCRIPT),
            )
    return found


@dataclass(frozen=True)
class Snapshot:
    revision: str
    engine: str
    parts: tuple[Part, ...]
    claims: dict[ClaimKey, Claim]
    windows: dict[WindowKey, Window]
    rules: dict[str, Rule]
    frame: Object
    contracts: dict[str, str]


def contract_rules(
    contract: Object,
    part: str,
    *,
    mount: str = "",
) -> dict[str, tuple[str, str | None]]:
    """Return the rule kinds and contract content for one complete part."""
    rules: dict[str, tuple[str, str | None]] = {}
    if not mount:
        rules.update(
            {
                (f"{name}/{part}" if part else name): (kind, None)
                for name, kind in BUILT_IN_RULES.items()
            }
        )
    for raw in array(contract["rules"]):
        row = obj(raw)
        name = text(row["id"])
        require(
            name not in rules
            and not any(
                name == built_in or name.startswith(f"{built_in}/") for built_in in BUILT_IN_RULES
            ),
            f"duplicate or reserved rule ID: {name}",
        )
        rules[f"{mount}:{name}" if mount else name] = text(row["kind"]), digest(row)
    return rules


def _contracts(root: Path, files: Object, path: str) -> list[tuple[str, str, Object]]:
    pending = [("", path)]
    found = []
    seen: set[str] = set()
    while pending:
        mount, path = pending.pop()
        require(path not in seen, f"repeated release contract: {path}")
        seen.add(path)
        contract = obj(loads(bound_file(root, files, path).decode()))
        found.append((mount, path, contract))
        for raw in array(contract["components"]):
            component = obj(raw)
            if "inside" in component:
                label = text(component["label"])
                scope = f"{mount}:{label}" if mount else label
                pending.append((scope, Path(text(component["inside"])).as_posix()))
    return found


def read_snapshot(result: object, root: Path, revision: str, config: str) -> Snapshot:
    """Bind a live frame to the checkout and read its complete rule and window inventories."""
    envelope = obj(result)
    require(envelope.get("outcome") == "verdict" and "refusal" not in envelope, "no accepted frame")
    require(
        envelope.get("config") == str(repository_file(root, config)), "wrong scan configuration"
    )
    frame = obj(envelope["frame"])
    require(frame["protocol"] == "archkeel-core-frame-1", "wrong frame protocol")
    engine = text(frame["engine"])
    require(engine.startswith("archkeel-core "), "wrong engine")
    self_test = obj(frame["self_test"])
    collect = obj(self_test["collect"])
    require(
        obj(collect["request"])["snapshot"]
        == {"root": str(root), "git_head": revision, "dirty": False},
        "snapshot differs",
    )
    files = obj(collect["contract_files"])
    parts = _parts(root, config, frame, files)
    require(bool(parts), "no contract parts")
    found_claims: dict[ClaimKey, Claim] = {}
    rules: dict[str, Rule] = {}
    bound_contracts: dict[str, str] = {}
    declared_rules: dict[str, str] = {}
    frame_rules = obj(frame["rules"])
    premises = obj(frame.get("premises", {}))
    if "system" in frame:
        require(frame["contract_digest"] == files.get(config), "system digest differs")
        bound_contracts[config] = text(files[config])
    for part in parts:
        expected: dict[str, tuple[str, str | None]] = {}
        for mount, path, contract in _contracts(root, files, part.contract):
            bound_contracts[path] = text(files[path])
            rows = contract_rules(contract, part.id, mount=mount)
            require(not (rows.keys() & expected.keys()), "duplicate contract rule")
            expected.update(rows)
            qualified = tuple(
                id_ for id_, (_, definition) in rows.items() if definition is not None
            )
            declared_rules.update({id_: rows[id_][0] for id_ in qualified})
            claim_scope = "/".join(filter(None, (part.id, mount)))
            found_claims.update(
                claims(
                    frame,
                    claim_scope,
                    qualified + (part.inventory,),
                    part.inventory,
                    contract,
                    mount=mount,
                )
            )
        generated = [id_ for id_ in part.rules if id_ not in expected]
        if len(generated) == 1 and array(frame_rules[generated[0]])[0] == "uml_target":
            expected[generated[0]] = "uml_target", None
        require(
            len(part.rules) == len(expected) and set(expected) == set(part.rules),
            "part rule rows differ",
        )
        if not part.id:
            require(frame["contract_digest"] == files.get(part.contract), "contract digest differs")
        for id_, (expected_kind, definition) in expected.items():
            kind, status = array(frame_rules[id_])
            require(kind == expected_kind, f"wrong rule kind: {id_}")
            rules[id_] = Rule(
                expected_kind, Status(text(status)), definition, digest(premises.get(id_, []))
            )
    require(
        declared_rules == obj(obj(self_test["contract"])["rules"]), "reported contract rules differ"
    )
    return Snapshot(
        revision,
        engine,
        parts,
        found_claims,
        _windows(frame, parts),
        rules,
        frame,
        bound_contracts,
    )


def _claim_changes(base: Snapshot, candidate: Snapshot) -> tuple[ClaimChange, ...]:
    changed = []
    for key in sorted(base.claims.keys() | candidate.claims.keys()):
        part, _, id_ = key
        before, after = base.claims.get(key), candidate.claims.get(key)
        if before != after:
            change = (
                Change.ADDED
                if before is None
                else Change.REMOVED
                if after is None
                else Change.CHANGED
            )
            expanded = expanded_fields(before, after) if before and after else ()
            changed.append(ClaimChange(part, id_, change, before, after, expanded))
    return tuple(changed)


def _compare(root: Path, base: Snapshot, candidate: Snapshot) -> Comparison:
    require(base.engine == candidate.engine, "the two scans used different cores")
    require(
        [part.identity() for part in base.parts] == [part.identity() for part in candidate.parts],
        "contract identity differs",
    )
    claims = _claim_changes(base, candidate)
    new = {
        key: window
        for key, window in candidate.windows.items()
        if new_identity(window, base.windows.get(key))
    }
    removed = {key: base.windows[key] for key in base.windows.keys() - candidate.windows.keys()}
    changes = tuple(
        WindowChange(base.windows[key], candidate.windows[key])
        for key in sorted(base.windows.keys() & candidate.windows.keys())
        if base.windows[key] != candidate.windows[key]
    )
    moves = tuple(
        WindowChange(removed.pop(old), new.pop(fresh), evidence)
        for old, fresh, evidence in proven_moves(
            root,
            base.revision,
            candidate.revision,
            base.frame,
            candidate.frame,
            removed,
            new,
        )
        if (removed[old].state, removed[old].rules, removed[old].diagnosis, removed[old].pair)
        == (new[fresh].state, new[fresh].rules, new[fresh].diagnosis, new[fresh].pair)
    )
    door_pairs = read_scope(base.frame).door_pairs if "scope_holds" in base.frame else {}
    pair_changes = compare_pairs(base.windows, new, door_pairs)
    rules = tuple(
        RuleChange(id_, base.rules.get(id_), candidate.rules.get(id_))
        for id_ in sorted(base.rules.keys() | candidate.rules.keys())
        if base.rules.get(id_) != candidate.rules.get(id_)
    )
    affected = {rule.id for rule in rules}
    for change in claims:
        for entry in (change.before, change.after):
            if entry is not None:
                affected.update(entry.rules)
    for window in (*new.values(), *removed.values()):
        affected.update(window.rules)
    for pair in (*changes, *moves):
        affected.update(pair.before.rules + pair.after.rules)
    for pair_change in pair_changes.all():
        affected.update(candidate.windows[pair_change.inventory, pair_change.new_id].rules)
    return Comparison(
        base.revision,
        candidate.revision,
        claims,
        tuple(new[key] for key in sorted(new)),
        tuple(removed[key] for key in sorted(removed)),
        moves,
        changes,
        rules,
        tuple(sorted(affected)),
        text(base.frame["contract_digest"]),
        text(candidate.frame["contract_digest"]),
        candidate.engine,
        base.contracts,
        candidate.contracts,
        pair_changes,
    )


def compare_revisions(
    root: Path,
    base_root: Path,
    trusted_base: str,
    config: str,
    capture: Capture,
) -> Comparison:
    """Reject a foreign base before the core reads any source."""
    root, base_root = root.resolve(), base_root.resolve()
    head, repository = revision(root)
    base, base_repository = revision(base_root)
    require(repository == base_repository, "base belongs to a different repository")
    require(trusted_base == base, "base checkout differs from the trusted revision")
    try:
        git(root, "merge-base", "--is-ancestor", trusted_base, head)
    except ValueError as error:
        raise ValueError("trusted base is not an ancestor of the candidate") from error
    after = read_snapshot(capture(root, config), root, head, config)
    before = (
        after
        if root == base_root
        else read_snapshot(capture(base_root, config), base_root, base, config)
    )
    require(revision(root)[0] == head and revision(base_root)[0] == base, "checkout changed")
    return _compare(root, before, after)
