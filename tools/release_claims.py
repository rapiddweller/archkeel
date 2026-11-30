# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read contract claims and their rule links from bound release inputs."""

from collections import defaultdict
from dataclasses import dataclass
from enum import StrEnum

from tools.release_inputs import Object, array, digest, obj, optional_text, require, text


class ClaimKind(StrEnum):
    PREMISE = "premise"
    APPROVAL = "approval"
    PATTERN = "pattern"
    DECLARED_REACH = "declared_reach"
    EXTERNAL_USER = "external_user"


ClaimKey = tuple[str, ClaimKind, str]


@dataclass(frozen=True)
class Claim:
    kind: ClaimKind
    digest: str
    approved_by: str | None
    decided_by: str | None
    authored_by: str | None
    rules: tuple[str, ...]
    content: Object


def expanded_fields(before: Claim, after: Claim) -> tuple[str, ...]:
    """Name lists that gain members without losing a member."""
    fields = []
    for field in ("loads", "changes", "covers", "members", "external_users"):
        old = {digest(value) for value in array(before.content.get(field, []))}
        new = {digest(value) for value in array(after.content.get(field, []))}
        if old < new:
            fields.append(field)
    return tuple(fields)


def _claim(kind: ClaimKind, payload: Object, rules: set[str]) -> Claim:
    return Claim(
        kind,
        digest(payload),
        optional_text(payload.get("approved_by")),
        optional_text(payload.get("decided_by")),
        optional_text(payload.get("authored_by")),
        tuple(sorted(rules)),
        payload,
    )


def approval_links(frame: Object) -> dict[tuple[str, str | None], set[str]]:
    """Index the premises that the core says a passing rule used."""
    links: dict[tuple[str, str | None], set[str]] = defaultdict(set)
    for rule, rows in obj(frame.get("premises", {})).items():
        for raw in array(rows):
            row = obj(raw)
            if "approval" in row:
                approval = obj(row["approval"])
                key = text(approval["premise_id"]), optional_text(approval.get("pattern_id"))
                links[key].add(rule)
    return links


def claims(
    frame: Object,
    part: str,
    rules: tuple[str, ...],
    inventory: str,
    contract: Object,
    *,
    mount: str = "",
) -> dict[ClaimKey, Claim]:
    premises = obj(frame.get("premises", {}))
    approvals = approval_links(frame)
    kinds: dict[str, set[str]] = defaultdict(set)
    user_reaches: dict[str, set[str]] = defaultdict(set)
    for rule in rules:
        for raw in array(premises.get(rule, [])):
            used = obj(raw)
            kind = text(used["kind"])
            kinds[kind].add(rule)
            if kind == "user_code_outside_product":
                user_reaches[text(used["subject"])].add(rule)
    failed_reaches: dict[str, set[str]] = defaultdict(set)
    for rule, ids in obj(frame.get("fail_from_declared_reach", {})).items():
        for id_ in map(text, array(ids)):
            failed_reaches[id_].add(rule)
    declarations = obj(contract.get("declarations", {}))
    found: dict[ClaimKey, Claim] = {}
    for section, kind in (
        ("premises", ClaimKind.PREMISE),
        ("trojan_horse_reach", ClaimKind.DECLARED_REACH),
        ("door_reach", ClaimKind.DECLARED_REACH),
        ("window_patterns", ClaimKind.PATTERN),
    ):
        for raw in array(declarations.get(section, [])):
            entry = obj(raw)
            id_ = text(entry["id"])
            typed = kind
            if kind == ClaimKind.DECLARED_REACH and "premise_id" in entry:
                typed = ClaimKind.APPROVAL
            key = (part, kind, id_)
            require(key not in found, f"duplicate release claim: {id_}")
            matching: set[str] = set()
            if typed == ClaimKind.PREMISE:
                matching |= kinds[text(entry["name"])]
                matching.update(
                    rule
                    for (premise, _), readers in approvals.items()
                    if premise == id_
                    for rule in readers
                )
            if typed in (ClaimKind.PATTERN, ClaimKind.APPROVAL):
                pattern = id_ if typed == ClaimKind.PATTERN else None
                matching |= approvals.get((text(entry["premise_id"]), pattern), set())
                if typed != ClaimKind.PATTERN or "members" in entry:
                    matching.add(inventory)
            if typed == ClaimKind.DECLARED_REACH:
                # The frame gives legacy PASS sites in prose, so keep all its legacy readers.
                matching |= user_reaches[id_] | kinds["trojan_horse_reach"] | failed_reaches[id_]
            found[key] = _claim(typed, entry, matching.intersection(rules))
    for raw in array(contract["rules"]):
        definition = obj(raw)
        rule_id = text(definition["id"])
        if mount:
            rule_id = f"{mount}:{rule_id}"
        users: dict[str, list[Object]] = defaultdict(list)
        for user in map(obj, array(definition.get("external_users", []))):
            users[text(user["symbol"])].append(user)
        for symbol, entries in users.items():
            identity = f"{rule_id}:{symbol}"
            external = part, ClaimKind.EXTERNAL_USER, identity
            require(external not in found, f"duplicate release claim: {identity}")
            found[external] = _claim(
                ClaimKind.EXTERNAL_USER,
                {
                    "external_users": sorted(entries, key=digest),
                    "decided_by": definition.get("decided_by"),
                },
                {rule_id},
            )
    return found
