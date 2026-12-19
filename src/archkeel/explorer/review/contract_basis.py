# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project explicit contract links from the selected snapshot, without deciding their effect."""

import json
import sqlite3
from collections.abc import Iterator, Mapping
from pathlib import Path

from ..map.relations import collect_grants
from ..records.filters import number_arg, require_component, text_arg
from ..records.locations import Row
from ..records.ownership import element_owners, owned_elements
from ..records.pages import ANSWER_BYTES, bounded, cursor_scope, detail_page, fit_page, parse_cursor
from ..records.rows import ArtifactKind, record_object, row_iter, strings
from ..snapshot.store import SnapshotIdentity
from ..verification.finding import with_source_references
from ..verification.projection import read_gaps, read_rule_premises, read_rule_windows
from .identity import review_identity

_SYMBOL_PREMISES = frozenset({"exact_source", "external_user"})
# Rule-wide rows belong to no component. A component filter keeps them: they prove that the rule
# measured the files, so an empty result there is not a missing measurement.
_RULE_WIDE = frozenset({"engineering coverage", "engineering hold"})


def _hold_gaps(hold: Row) -> Iterator[str | None]:
    gaps = strings(hold, "gap_ids") if hold.get("gap_ids") is not None else []
    if not gaps:
        yield None
    yield from gaps


def _engineering_links(
    frame: Row, locations: Row, owners: dict[str, str], rule: str
) -> Iterator[Row]:
    for key, raw in record_object(frame.get("engineering") or {}).items():
        if rule and key != rule:
            continue
        inventory = record_object(raw)
        basis = {"rule": key, "complete": inventory["complete"]}
        if "effect" in inventory:
            basis["effect"] = inventory["effect"]
        files = record_object(inventory.get("files") or {})
        counts: Row = {}
        if files:
            counts = {
                "files_selected": files["selected"],
                "files_read": files["read"],
                "files_unattributed": files["unattributed"],
                "files_by_component": record_object(files["by_component"]),
            }
        yield {"kind": "engineering coverage", **basis, **counts}
        for hold in row_iter(inventory["holds"]):
            for gap in _hold_gaps(hold):
                yield {
                    **hold,
                    "gap_ids": [gap] if gap is not None else [],
                    "kind": "engineering hold",
                    "hold_kind": hold["kind"],
                    **basis,
                }
        for observation in row_iter(inventory["sites"]):
            locs = list(row_iter(observation.get("locations")))
            first: object = (
                locs[0]
                if locs
                else next(
                    (
                        record_object(locations[e])
                        for e in strings(observation, "evidence")
                        if e in locations
                    ),
                    {},
                )
            )
            path = text_arg(record_object(first), "path", "")
            if "max" in observation:
                path = text_arg(observation, "source", "")
            yield {
                **basis,
                **observation,
                "kind": "engineering observation",
                "component": owners.get(path),
            }


def _links(
    db: sqlite3.Connection, frame: Row, docs: dict[str, Row], owners: dict[str, str]
) -> Iterator[Row]:
    verification = record_object(frame.get("verification") or {})
    for component, doc in docs.items():
        for group, entries in record_object(doc.get("declarations") or {}).items():
            if not isinstance(entries, list):
                continue
            for entry in entries:
                if not isinstance(entry, dict) or not isinstance(entry.get("id"), str):
                    continue
                site = entry.get("site")
                if not isinstance(site, dict):
                    site = {}
                path = text_arg(site, "path", "")
                yield {
                    "kind": group,
                    "component": owners.get(path) if path else component,
                    "declared_in": component,
                    "declaration": entry["id"],
                    "premise": entry.get("premise_id"),
                    "path": path,
                }
    premises_by_rule = record_object(frame.get("premises") or {})
    subjects = {
        text_arg(premise, "subject")
        for entries in premises_by_rule.values()
        for premise in row_iter(entries)
        if premise.get("kind") in _SYMBOL_PREMISES
    }
    exact: dict[str, str] = {}
    if subjects:
        definitions: dict[str, str] = dict(
            db.execute(
                """SELECT name,id FROM element WHERE name IN (SELECT value FROM json_each(?))
               AND (id LIKE 'definition:%' OR id LIKE 'definition@%')
               GROUP BY name HAVING count(*)=1""",
                (json.dumps(sorted(subjects)),),
            )
        )
        components = {
            key: key.removeprefix("component:")
            for (key,) in db.execute("SELECT id FROM element WHERE kind='component'")
        }
        resolved = element_owners(db, set(definitions.values()), components)
        exact = {name: resolved[key] for name, key in definitions.items() if key in resolved}
    for rule, premises in premises_by_rule.items():
        for premise in row_iter(premises):
            decision = record_object(premise.get("approval") or {})
            external = record_object(premise.get("external_review") or {})
            subject = text_arg(premise, "subject")
            kind = premise.get("kind")
            yield {
                "kind": "premise",
                "rule": rule,
                "premise_kind": kind,
                "subject": subject,
                "premise": decision.get("premise_id", external.get("digest")),
                "component": exact.get(subject) if kind in _SYMBOL_PREMISES else None,
                "declaration": decision.get("pattern_id"),
            }
    for rule, patterns in record_object(frame.get("window_patterns") or {}).items():
        for key, raw in record_object(patterns).items():
            pattern = record_object(raw)
            accepted = record_object(pattern["accepted"])
            yield {
                "kind": "pattern",
                "rule": rule,
                "declaration": key,
                "accepted": accepted["count"],
                "expected": pattern["expected"],
            }
    published = list(row_iter(verification.get("gaps")))
    unique: dict[str, Row | None] = {}
    for item in published:
        key = text_arg(item, "id")
        unique[key] = None if key in unique else item
    for rule, holds in record_object(frame.get("rule_holds") or {}).items():
        for hold in row_iter(holds):
            for gap in _hold_gaps(hold):
                if gap is None:
                    yield {"kind": "hold", "rule": rule, "reason": hold.get("reason")}
                    continue
                link: Row = {"kind": "hold", "rule": rule, "gap": gap, "reason": hold.get("reason")}
                if (detail := unique.get(gap)) is not None:
                    link["gap_reason"] = detail["reason"]
                    link["locations"] = detail.get("locations", [])
                yield link
    for item in published:
        yield {"kind": "gap", "rule": item.get("rule"), "gap": item["id"], "reason": item["reason"]}
    failures = record_object(frame.get("fail_from_declared_reach") or {})
    for rule in failures:
        for key in strings(failures, rule):
            yield {"kind": "declared reach", "rule": rule, "declaration": key}


def _windows(frame: Row, owners: dict[str, str]) -> Iterator[Row]:
    verification = record_object(frame.get("verification") or {})
    readers: dict[str, set[str]] = {}
    for rule, raw in record_object(frame.get("rule_windows") or {}).items():
        reach = record_object(raw)
        ids = set(strings(reach, "ids"))
        for key in ids:
            readers.setdefault(key, set()).add(rule)
        if reach.get("count") != len(ids):
            yield {
                "kind": "window inventory",
                "rule": rule,
                "reason": "The published window IDs do not establish the full inventory.",
            }
    for window in row_iter(verification.get("windows")):
        approval = record_object(window.get("approval") or {})
        window_id = text_arg(window, "id")
        owner = text_arg(window, "rule")
        rules = readers.pop(window_id, set()) | {owner}
        for location in list(row_iter(window.get("locations"))) or [{}]:
            path = text_arg(location, "path", "")
            site = {
                "kind": "window",
                "window": window["id"],
                "window_rule": owner,
                "open": window["open"],
                "premise": approval.get("premise_id"),
                "declaration": approval.get("pattern_id"),
                "reason": window.get("cause"),
                "component": owners.get(path),
                "path": path,
                "line": location.get("line"),
            }
            for rule in sorted(rules):
                yield {**site, "rule": rule}
    for key in sorted(readers):
        for rule in sorted(readers[key]):
            yield {"kind": "window", "window": key, "rule": rule}


def _finding_ids(db: sqlite3.Connection, rule: str, declaration: str, scope: set[str]) -> list[str]:
    # Read locations only for the requested page.
    components = [key for key in scope if key.startswith("component:")]
    rows = db.execute(
        """SELECT id FROM violation
           WHERE contract_declaration IS NOT NULL
             AND (:rule='' OR rule=:rule)
             AND (:key='' OR contract_declaration=:key)
             AND (:all_components OR EXISTS (
                 SELECT 1 FROM json_each(violation.body_json,'$.components')
                 WHERE 'component:' || value IN (SELECT value FROM json_each(:scope))))
           ORDER BY id""",
        {
            "rule": rule,
            "key": declaration,
            "all_components": not scope,
            "scope": json.dumps(components),
        },
    )
    return [key for (key,) in rows]


def _finding_links(db: sqlite3.Connection, ids: list[str]) -> Iterator[Row]:
    for rule, key, source, target, cause, places, subject in db.execute(
        """SELECT rule,contract_declaration,source_component,
                  target,cause,body_json->'locations',finding_id
           FROM violation WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id""",
        (json.dumps(ids),),
    ):
        link: Row = {
            "kind": "finding",
            "rule": rule,
            "declaration": key,
            "component": source,
            "reason": target or cause,
            "locations": json.loads(places) if places is not None else [],
        }
        if subject is not None:
            link["subject"] = subject
        yield link


def _load_basis_tables(db: sqlite3.Connection, *, all_links: bool) -> Row:
    summary = db.execute(
        "SELECT engineering_unavailable FROM verification_summary LIMIT 1"
    ).fetchone()
    eng_unavail = json.loads(summary[0]) if summary and summary[0] else None
    engineering = {
        str(rule): json.loads(body_json)
        for rule, body_json in db.execute(
            "SELECT rule, body_json FROM engineering_observation ORDER BY rule"
        )
    }
    rationales = {
        str(rule): str(text) for rule, text in db.execute("SELECT rule, text FROM rationale")
    }
    premises = read_rule_premises(db)
    frame: Row = {
        "premises": premises,
        "engineering": engineering,
        "engineering_unavailable": eng_unavail,
        "rule_rationales": rationales,
        "locations": {},
    }
    if not all_links:
        return frame
    patterns: dict[str, dict[str, object]] = {}
    for rule, pat_id, body_json in db.execute(
        "SELECT rule, pattern_id, body_json FROM window_pattern ORDER BY rule, seq"
    ):
        if pat_id is not None:
            patterns.setdefault(str(rule), {})[str(pat_id)] = json.loads(body_json)
    holds: dict[str, list[Row]] = {}
    for rule, cause, detail, gap_ids_json in db.execute(
        "SELECT rule, cause, detail, gap_ids_json FROM rule_hold ORDER BY rule, seq"
    ):
        hold: Row = {"kind": str(cause), "gap_ids": json.loads(gap_ids_json or "[]")}
        if detail is not None:
            hold["reason"] = str(detail)
        holds.setdefault(str(rule), []).append(hold)
    fail_reach = {
        str(rule): json.loads(reach_json)
        for rule, reach_json in db.execute(
            "SELECT id, fail_from_declared_reach_json FROM rule_verdict "
            "WHERE fail_from_declared_reach_json IS NOT NULL"
        )
    }
    rule_windows = read_rule_windows(db)
    rules = [
        {"id": str(r), "status": str(s)}
        for r, s in db.execute("SELECT id, status FROM rule_verdict ORDER BY id")
    ]
    windows = [
        json.loads(body_json)
        for (body_json,) in db.execute(
            "SELECT body_json FROM verification_window ORDER BY rule, id"
        )
    ]
    frame.update(
        window_patterns=patterns,
        rule_holds=holds,
        fail_from_declared_reach=fail_reach,
        rule_windows=rule_windows,
        verification={"rules": rules, "windows": windows, "gaps": read_gaps(db)},
    )
    return frame


def contract_basis(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snapshot: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    kind: ArtifactKind,
) -> Row:
    """Return one page of published links. Missing links do not establish independence."""
    if text_arg(args, "question", "") or text_arg(args, "principle", ""):
        raise ValueError("the contract view accepts rule, declaration and component filters")
    section = text_arg(args, "section", "")
    if section not in ("", "engineering"):
        raise ValueError("the contract view accepts only the engineering section filter")
    engineering_only = section == "engineering"
    rule = text_arg(args, "rule", "")
    declaration = text_arg(args, "declaration", "")
    component = text_arg(args, "component", "")
    require_component(db, component)
    limit = number_arg(args, "limit", 8, 25)
    identity, docs = review_identity(db, root, snapshot, kind, current, digests, selected=True)
    frame: Row = {}
    if kind is ArtifactKind.VERIFICATION:
        frame = _load_basis_tables(db, all_links=not engineering_only)
    if (hold := frame.get("engineering_unavailable")) is not None:
        identity["engineering_unavailable"] = hold
    owners = {
        path: parent.removeprefix("component:")
        for path, parent in db.execute(
            """SELECT path,parent FROM element
               WHERE kind='module' AND path IS NOT NULL
               GROUP BY path HAVING count(DISTINCT parent)=1"""
        )
        if parent.startswith("component:")
    }
    scope = owned_elements(db, [f"component:{component}"]) if component else set()
    locations = record_object(frame.get("locations") or {})
    verification = record_object(frame.get("verification") or {})
    links: list[Row] = [
        {"kind": "rule", "rule": verdict["id"], "status": verdict["status"]}
        for verdict in row_iter(verification.get("rules"))
    ]
    links.extend(_engineering_links(frame, locations, owners, rule))
    ids: list[str] = []
    if not engineering_only:
        links.extend(_links(db, frame, docs, owners))
        links.extend(
            {"kind": "grant", "component": grant["consumer"], "declaration": grant["declaration"]}
            for grant in collect_grants(db, docs, "", "", "", None, False)
        )
        if kind is ArtifactKind.VERIFICATION:
            ids = _finding_ids(db, rule, declaration, scope)
            for source, key, check in db.execute(
                """SELECT DISTINCT source_component,contract_declaration,rule
                   FROM access_conformance
                   WHERE contract_declaration IS NOT NULL ORDER BY 1,2,3"""
            ):
                links.append(
                    {"kind": "access", "component": source, "declaration": key, "rule": check}
                )
        links.extend(_windows(frame, owners))
    patterns = {
        r["declaration"]
        for r in links
        if r.get("declaration")
        and (f"component:{r.get('component')}" in scope or r.get("declared_in") == component)
    }
    items = [
        r
        for r in links
        if (not rule or r.get("rule") == rule)
        and (not declaration or r.get("declaration") == declaration)
        and (
            not component
            or f"component:{r.get('component')}" in scope
            or r.get("declared_in") == component
            or (not r.get("component") and r.get("declaration") in patterns)
            or (engineering_only and r["kind"] in _RULE_WIDE)
        )
    ]
    token = cursor_scope(
        snapshot, "contract", identity, bool(docs), rule, declaration, component, section
    )
    total = len(items) + len(ids)
    detail_row = text_arg(args, "detail_row", "")
    start = parse_cursor(detail_row or text_arg(args, "cursor", ""), token, total, "contract")
    if detail_row:
        if text_arg(args, "cursor", ""):
            raise ValueError("detail row cannot be combined with a list cursor")
    elif text_arg(args, "detail_cursor", ""):
        raise ValueError("detail cursor requires a detail row")
    stop = start + (1 if detail_row else limit)
    page_ids = ids[max(0, start - len(items)) : max(0, stop - len(items))]
    selected = items[start:stop]
    if page_ids:
        selected = [*selected, *_finding_links(db, page_ids)]
    stated = record_object(frame.get("rule_rationales") or {})
    # A large rationale must not block every page of the rule.
    named_rules = {name for item in selected if isinstance(name := item.get("rule"), str)}
    rationales = {
        key: stated[key]
        for key in named_rules
        if key in stated and len(json.dumps({key: stated[key]}).encode()) <= ANSWER_BYTES // 4
    }
    for item in selected:
        key = item.get("rule")
        if (
            item["kind"] in {"engineering coverage", "rule"}
            and isinstance(key, str)
            and key in stated
            and key not in rationales
        ):
            item["rationale"] = stated[key]
        if item["kind"] == "engineering observation" and not item.get("locations"):
            item["locations"] = [locations[e] for e in strings(item, "evidence") if e in locations]
        # The count is Eval's. The Explorer only picks the requested component from it.
        by_component = item.pop("files_by_component", None)
        if by_component is not None and component:
            item["component_files"] = record_object(by_component).get(component, 0)
            # Files without one owner may belong to this component, so its count is a lower bound.
            item["component_proven"] = item["files_unattributed"] == 0
    page = [with_source_references(db, item) for item in selected]
    if detail_row:
        detail_scope = cursor_scope(token, "contract_detail", start)
        return detail_page(
            snapshot,
            detail_row,
            json.dumps(page[0]),
            text_arg(args, "detail_cursor", ""),
            detail_scope,
        )
    for index, item in enumerate(page):
        if "rationale" in item or len(json.dumps(item).encode()) > ANSWER_BYTES // 2:
            summary: Row = {
                "kind": item["kind"],
                "detail_truncated": True,
                "detail_row": f"{token}:{start + index}",
            }
            for key in ("id", "rule"):
                if (
                    isinstance(value := item.get(key), str)
                    and len(json.dumps(value).encode()) <= 256
                ):
                    summary[key] = value
            page[index] = summary

    def render(size: int) -> Row:
        end = start + size
        named = sorted({str(r["rule"]) for r in page[:size] if r.get("rule") in rationales})
        return identity | {
            "view": "contract",
            "untrusted": True,
            "documents_available": bool(docs),
            "rationales": {rule: rationales[rule] for rule in named},
            "items": page[:size],
            "total": total,
            "truncated": end < total,
            "next_cursor": f"{token}:{end}" if end < total else None,
        }

    return bounded(fit_page(render, len(page)))
