# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project canonical verdict findings and undecided rules from a Core frame into snapshot rows."""

from __future__ import annotations

from collections.abc import Iterable, Mapping

from archkeel.explorer_finding import (
    canonical_finding_fields,
    finding_at,
    finding_basis,
    finding_components,
    finding_subject,
    unknown_rule_row,
)
from archkeel.explorer_pages import ANSWER_BYTES
from archkeel.explorer_verdict import Finding, Unknown, VerdictRows

from .core_exit import Outcome, exit_for, rule_views, verdict_view
from .core_frame import CoreError, CoreFrame, RuleStatus
from .core_json import as_count, as_object, as_text, as_text_list, as_texts


def _owner_of(
    name: object,
    component_ids: set[str],
    module_owner: Mapping[str, str],
    path_owner: Mapping[str, str],
) -> str | None:
    """Resolve one canonical component, module, or file identifier to its component id."""
    if not isinstance(name, str) or not name:
        return None
    if name in component_ids:
        return name
    return module_owner.get(name) or path_owner.get(name)


def _canonical_extra_components(
    canonical: Mapping[str, object],
    component_ids: set[str],
    module_owner: Mapping[str, str],
    path_owner: Mapping[str, str],
) -> list[str]:
    """Derive participant component ids directly from canonical finding fields and topology."""
    extra: list[str] = []
    if isinstance(path := canonical.get("path"), list):
        for step in path:
            if not isinstance(step, Mapping):
                continue
            for key in ("source_component", "target_component"):
                if isinstance(comp := step.get(key), str) and comp:
                    extra.append(comp)
            for key in ("from", "to", "source", "target"):
                if owner := _owner_of(step.get(key), component_ids, module_owner, path_owner):
                    extra.append(owner)
            if isinstance(step_locations := step.get("locations"), list):
                for place in step_locations:
                    if (
                        isinstance(place, Mapping)
                        and isinstance(loc_path := place.get("path"), str)
                        and (owner := path_owner.get(loc_path))
                    ):
                        extra.append(owner)
    if isinstance(members := canonical.get("members"), list):
        for member in members:
            if owner := _owner_of(member, component_ids, module_owner, path_owner):
                extra.append(owner)
    if canonical.get("source_component") is None:
        if owner := _owner_of(canonical.get("source"), component_ids, module_owner, path_owner):
            extra.append(owner)
    if (
        canonical.get("source_component") is None
        and canonical.get("target_component") is None
        and isinstance(locations := canonical.get("locations"), list)
    ):
        for place in locations:
            if (
                isinstance(place, Mapping)
                and isinstance(loc_path := place.get("path"), str)
                and (owner := path_owner.get(loc_path))
            ):
                extra.append(owner)
    return extra


def _canonical_findings(frame: CoreFrame, document: Mapping[str, object]) -> tuple[Finding, ...]:
    """Build violation rows from canonical `frame["verification"]["findings"]` (SPOT)."""
    topology = frame.topology
    if topology is None:
        raise CoreError("the core did not give Explorer topology")
    verification = document.get("verification")
    if not isinstance(verification, Mapping) or not isinstance(
        raw_rows := verification.get("findings"), list
    ):
        raise CoreError("the core frame has no canonical verification.findings")
    component_ids = {component.id for component in topology.components}
    module_owner = {
        module.name: module.component for module in topology.modules if module.component is not None
    }
    path_owner = {
        module.path: module.component for module in topology.modules if module.component is not None
    }
    built: list[Finding] = []
    for entry in raw_rows:
        canonical = canonical_finding_fields(as_object(entry, "verification.findings[]"))
        rule = as_text(canonical["rule"], "verification.findings[].rule")
        extra = _canonical_extra_components(canonical, component_ids, module_owner, path_owner)
        built.append(
            Finding(
                rule,
                finding_subject(canonical),
                finding_at(canonical),
                finding_basis(canonical.get("origin")),
                finding_components(canonical, extra),
                None,
                canonical,
            )
        )
    return tuple(built)


def _undecided_rules(document: Mapping[str, object]) -> tuple[Unknown, ...]:
    """Index undecided rules from canonical `frame["verification"]["unknown"]`."""
    verification = document.get("verification")
    if not isinstance(verification, Mapping) or not isinstance(
        raw_rows := verification.get("unknown"), list
    ):
        raise CoreError("the core frame has no canonical verification.unknown")
    return tuple(
        unknown_rule_row(as_object(entry, "verification.unknown[]"), ANSWER_BYTES // 4)
        for entry in raw_rows
    )


def _verdict_rows(
    frame: CoreFrame,
    document: Mapping[str, object],
    digests: Mapping[str, str],
    assessed: Iterable[str],
) -> VerdictRows:
    """Copy the verdict rows of the frame. The core decided them; nothing is decided again."""
    if frame.topology is None:
        raise CoreError("the core did not give Explorer topology")

    def place(keys: tuple[str, ...]) -> str | None:
        return next(
            (f"{found.path}:{found.line}" for key in keys if (found := frame.locations.get(key))),
            None,
        )

    findings = _canonical_findings(frame, document)
    unknowns = (
        *(Unknown(gap.kind, gap.subject, gap.reason, None, part=gap.part) for gap in frame.gaps),
        *(
            Unknown(
                gap.kind,
                ", ".join(gap.subjects),
                gap.reason,
                place(gap.evidence),
                fact_id=gap.id,
                evidence=gap.evidence,
                part=gap.part,
                subjects=gap.subjects,
                detail=gap.detail,
            )
            for gap in frame.collection_gaps
        ),
        *_undecided_rules(document),
    )
    verif = as_object(document.get("verification"), "verification")
    counts = as_object(verif.get("counts"), "verification.counts")
    ac = verif.get("access_conformance")
    ac_items = ac.get("items") if isinstance(ac, Mapping) else None
    locations = as_object(document.get("locations", {}), "locations")
    accesses = []
    for item in ac_items if isinstance(ac_items, list) else ():
        row = as_object(item, "access_conformance.items[]")
        evidence = as_text_list(row.get("evidence", []), "access_conformance.evidence")
        accesses.append(
            {**row, "locations": [locations[key] for key in evidence if key in locations]}
        )
    digest = document.get("contract_digest")
    # Approved windows can bind launch files outside the scanned module roots.
    freshness_inputs = digests if frame.premises.approvals else assessed
    return VerdictRows(
        frame.status.value,
        exit_for(Outcome.VERDICT, frame),
        as_count(counts.get(RuleStatus.FAIL.value), "verification.counts.FAIL"),
        as_count(counts.get(RuleStatus.UNKNOWN.value), "verification.counts.UNKNOWN"),
        None if digest is None else as_text(digest, "contract_digest"),
        as_texts(document.get("rule_rationales", {}), "rule_rationales"),
        findings,
        unknowns,
        {
            name: digests[name]
            for name in sorted(set(freshness_inputs))
            if len(digests.get(name, "")) == 64
        },
        frame.excluded_sources,
        tuple(rule_views(frame)),
        verdict_view(frame),
        tuple(accesses),
    )
