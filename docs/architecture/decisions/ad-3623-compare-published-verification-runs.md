# AD-3623: Compare the two saved verification runs

**Status.** Proposed.

A new verdict alone cannot show which findings changed. Studio pages can
omit findings. The SQLite violation row number changes when Core changes
the order of findings. Neither is a reliable way to match findings.

Use the same comparison for Studio and MCP. Read the two saved verification
frames through the existing snapshot leases and projection cache. Compare the full sets of Core finding IDs. Return counts for newly reported, still
reported and no longer reported IDs. Keep the two snapshot IDs, evaluated
revisions, verdicts, rule counts, scope and gap counts. Compare the published
stream states by part and whether the evaluated contract revision changed.
Missing or ambiguous stream evidence cannot establish equal coverage.

For unmatched old and new finding IDs, classify moved findings separately
without rewriting Core finding IDs (`newly_reported` and `no_longer_reported`
stay strict ID sets). Match only on a complete location-free semantic key
(`rule`, `source`, `target`, `cause`, `requires_cause`, `source_component`,
`target_component`, `observed_binding`, `contract_declaration`, `members`,
`path` edges and enclosing published element symbol from `element.body.declaration_evidence`)
while preserving multiplicity. Anchor identical-location pairs first.
Report a proven `moved` pair (when locations differ, `location_changed: true`)
or `id_changed` pair (when locations are identical, `location_changed: false`)
keeping both original IDs, evidence IDs, enclosing symbols and source locations
only when the match is 1-to-1, both source locations are valid, both evidence
ID lists are non-empty, both sides have a uniquely proven enclosing element
symbol, `contract_revision_changed` is false, `engine_changed` is not true
(nor missing on only one side, via `snapshot_meta.eval_build`) and
`coverage_changed` is false (including an order-independent digest of the
published `gaps` rows via `gaps_changed`).
Otherwise report `ambiguous_matches` with the uncertainty reason
(`contract_revision_changed`, `coverage_changed`, `coverage_unknown`,
`engine_changed`, `engine_unknown`, `missing_location`, `missing_evidence`,
`missing_enclosing_symbol`, `ambiguous_multiplicity`) and exact counts
(`old_count`, `new_count`, `extra_old`, `extra_new`). An unpaired finding whose rule became `UNKNOWN` (or was `UNKNOWN` in the
previous run) moves into `ambiguous_matches` with `rule_unknown` (or
`rule_was_unknown`), keeping both rule statuses and the published
`unknown_kind` (`unknown[*].why`) instead of appearing as a fix. Likewise, an
unpaired finding whose rule gained or changed `rule_hold` rows moves into
`ambiguous_matches` with `rule_hold_changed` (keeping both hold counts and
exposing `rule_holds_changed`). When `contract_revision_changed`,
`coverage_changed`, `coverage_unknown`, `engine_changed` or `engine_unknown`
applies to an unpaired finding without a more specific rule status or hold
change, it also moves into `ambiguous_matches` so it cannot appear as a proven
fix or a new violation. The summary reports `ambiguous_summary` with
one-sided (`old_only_*`, `new_only_*`) and two-sided (`both_sides_*`) group
and finding counts inside `ambiguous_matches` so uncertain additions and
removals remain visible without implying a fix.

A missing ID does not prove a fix. A change to a rule, an evidence site or
coverage can change the set of IDs. The comparison does not verify the live
tree, decide a verdict or change the gate. A missing run, missing revision,
incomplete list or ambiguous finding ID prevents comparison.

Keep up to five examples per group and five coverage rows per run. Mark
omissions. Single-finding examples and paginated items (`newly_reported`,
`no_longer_reported`, `persisting`) include `location`, full `locations`,
`locations_count` and `evidence` IDs. For `persisting` IDs, compare every
published finding field except identity and help prose (`id`, `rule`, `status`,
`guidance`, `rationale`) so changes such as `value`, `source` or
`largest_files` remain visible; report `persisting_changed_count` on the
summary, set `changed` on each `persisting` item, include `changed_fields`,
`previous_values` and `current_values` when changed, and prioritize changed
rows within the five summary examples. Keep whole examples within the 16 KiB
answer limit. Callers may pass optional `group`, `cursor` and `limit` (scoped
to both snapshots and evaluated contract revisions) to inspect all rows of
`newly_reported`, `no_longer_reported`, `persisting`, `moved`, `id_changed` or
`ambiguous_matches`. When an `ambiguous_matches` bucket exceeds the 16 KiB
page budget, pagination splits it into consecutive member-slice chunks that
keep all bucket metadata intact and add `bucket_index`, `chunk_index`,
`chunks_total`, `old_offset` and `new_offset` only on split buckets, setting
`total` to the expanded row count; a single member that still cannot fit
returns `not_available`. Studio checks both snapshot IDs before it shows changes in
the verification drawer.

[The comparison tests](../../../tests/test_explorer_comparison.py) exercise
a real rescan, the Studio drawer, reordered findings, coverage loss,
unavailable identities and the answer limit.
