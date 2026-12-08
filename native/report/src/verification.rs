// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The published verification result: one place that counts and groups the verdicts of a run.
//!
//! CLI, CI summary, MCP and Studio read this key of the frame. None of them counts or decides.
//! Today's frame keys stay as they are; this module adds the key `verification`, built only from
//! what the run already holds (`rules`, `details`, `rule_holds`, `explained`, `unknown_kinds`,
//! `premises`, `gaps`, `collection_gaps`, `coverage[].snapshot`, `scope`, `mode`).
//!
//! `verification` (object; absent in a refusal or a technical failure, which carry `outcome`):
//!
//! | field | JSON type | today |
//! |---|---|---|
//! | `kind` | `"current"` or `"discovery"` | NEW. `historical` is never written by the core: a reader that opens a stored frame sets it |
//! | `mode` | `"verification"` or `"discovery"` | copy of the frame key `mode` |
//! | `status` | `"PASS"`, `"CONDITIONAL_PASS"`, `"UNKNOWN"`, `"FAIL"` or `null` | copy of the frame key `status`; `null` in discovery (it never reads PASS) |
//! | `scope` | string (`"complete"` or the reason) | copy of the frame key `scope` |
//! | `revision` | `{git_head: string or null, dirty: boolean, contract_digest: string}` | NEW grouping of `coverage[].snapshot` and `contract_digest` |
//! | `counts` | `{PASS, CONDITIONAL_PASS, UNKNOWN, FAIL}`, each an integer | NEW: rules by verdict |
//! | `findings_count`, `gaps_count` | integer | NEW; the two are never summed |
//! | `findings` | array of Finding | NEW grouping of `details` (proven violations only) |
//! | `gaps` | array of Gap | NEW grouping of `gaps` and `collection_gaps` |
//! | `unknown` | array of Unknown | NEW grouping of `unknown_kinds`, `explained` and `rule_holds` |
//! | `premises` | array of Premise | NEW flat list of `premises` |
//!
//! Finding: `id` (string, the violation id), `rule` (string), `status` (`"FAIL"`),
//! `source_component` and `target_component` (string or null), `source` (string, the module),
//! `target` (string or null), `cause` (string), `evidence` (array of evidence ids),
//! `locations` (array of `{path: string, line: integer, column: integer, end_line: integer}`,
//! resolved from the frame key `locations`), `origin` (the evidence origin word),
//! `guidance` (string or null; null where the rule kind gives none), `from_declared_reach` (boolean).
//!
//! Gap (a coverage or contract gap, never a violation): `id` (string), `source`
//! (`"collection"` or `"contract"`), `kind` (the gap kind word), `rule` (string or null),
//! `reason` (string), `action` (string or null, the guidance that a gap row already has).
//!
//! Unknown (one per UNKNOWN rule): `rule`, `why` (`scope_incomplete`, `no_receipt`, `undecided`,
//! `ownership_blocker` or `no_decided_rule`), `missing` (string, the text of `explained`),
//! `holds` (array of `{kind, reason, gap_ids}`).
//!
//! Premise (one per premise of a PASS or CONDITIONAL_PASS rule): `rule`, `kind`, `subject`,
//! `premise_id` (string or null), `decided_by`, `authored_by`, `approved_by` (string or null,
//! from the approval that the premise carries).
