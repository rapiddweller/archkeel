# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""Generated from the core frame schema. Do not edit."""

from enum import StrEnum


class GapKind(StrEnum):
    """Why a part of a run has no decision of the core."""

    PRODUCER_NOT_VERIFIED = "producer_not_verified"
    IMPLICIT_TEST_EXCLUSION = "implicit_test_exclusion"
    REPLY_REFUSED = "reply_refused"
    REPLY_ABSENT = "reply_absent"
    MISSING_SOURCE = "missing_source"
    RULE_KIND_NOT_PORTED = "rule_kind_not_ported"
    BASE = "base"
    TREE_SCOPE = "tree_scope"
    SCOPE_PROOF = "scope_proof"
    CONTRACT_REFUSED = "contract_refused"
    SECTION = "section"
    REPORT = "report"
    OTHER = "other"
    PYTHON_INCOMPLETE = "python_incomplete"
    REPLIES = "replies"
    EXTERNAL_COLLECTOR = "external_collector"
    NO_DECIDED_RULE = "no_decided_rule"
    COLLECT = "collect"
    REQUEST_DIFFERS = "request_differs"
    PARSE_WORK_LIMIT = "parse_work_limit"
    REFERENCE_PROVENANCE = "reference.provenance"
    REFERENCE_NAMESPACE = "reference.namespace"
    REFERENCE_PUBLIC_OWNER = "reference.public_owner"
    REFERENCE_PUBLIC_UNDERSCORE = "reference.public_underscore"
    REFERENCE_DIRECTORY_UNSCANNED = "reference.directory_unscanned"
    CLOSED_WORLD_OBSERVED_FORBIDDEN = "closed_world.observed_forbidden"
    CLOSED_WORLD_DUPLICATE = "closed_world.duplicate"
    DECISION_CONFLICT = "decision.conflict"
    RATIONALE_PLACEHOLDER = "rationale.placeholder"
    RATIONALE_REPEATED = "rationale.repeated"
    RESPONSIBILITY_MISSING = "responsibility.missing"
    API_SURFACE_MISSING = "api_surface.missing"
    SIGNATURE_UNMEASURED = "signature.unmeasured"
    INTERFACE_UNDECLARED = "interface.undeclared"
    INTERFACE_USAGE_UNKNOWN = "interface.usage_unknown"
    INTERFACE_PLANNED_BUILT = "interface.planned_built"
    LIFECYCLE_PLANNED_BUILT = "lifecycle.planned_built"
    LIFECYCLE_PLANNED_REFERENCED = "lifecycle.planned_referenced"
    BOUNDARY_TYPE_POSITION = "boundary_type_position"
    BOUNDARY_TYPE_ALLOWANCE_STALE = "boundary_type_allowance_stale"
    UNUSED_ALLOWANCE = "unused_allowance"
    UNUSED_PUBLIC_UNDECIDED = "unused_public_undecided"
    UNUSED_PUBLIC_MISSING_ITEM = "unused_public_missing_item"
    TROJAN_HORSE_REACH_UNMATCHED = "trojan_horse_reach.unmatched"
    TROJAN_HORSE_REACH_AMBIGUOUS = "trojan_horse_reach.ambiguous"
    TROJAN_HORSE_REACH_REPEATED = "trojan_horse_reach.repeated"
    TROJAN_HORSE_REACH_INVALID = "trojan_horse_reach.invalid"
    TROJAN_HORSE_REACH_INSIDE = "trojan_horse_reach.inside"
    CONTRACT_HYGIENE_NOT_PORTED = "contract_hygiene_not_ported"
    CONTRACT_HYGIENE_NOT_READ = "contract_hygiene_not_read"
    HYGIENE_NOT_PORTED = CONTRACT_HYGIENE_NOT_PORTED
    HYGIENE_NOT_READ = CONTRACT_HYGIENE_NOT_READ
