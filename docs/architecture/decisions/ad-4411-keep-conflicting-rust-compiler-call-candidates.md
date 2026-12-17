# AD-4411: Keep conflicting Rust compiler call candidates

**Status.** Accepted. Applies [AD-4107](ad-4107-govern-structural-boundaries.md) and the
owner direction "Preserve what is known, inferred and unresolved".

## Problem

The Rust code index binds compiler call receipts to written call sites
(`collection/collectors/rust/src/call_sources.rs`). Before this change it discarded:

- every candidate of a site where the compiler reported two or more targets for one caller,
- a receipt whose target is not one scanned definition,
- a receipt whose span does not link to one scanned caller.

The written site then got the reason `no unique compiler call evidence`. That reason did not
tell the reader which of the three cases applied. A macro invocation such as `both!()` that
expands to `first(); second();` lost both real targets.

## Decision

1. One scanned target and no other target binds the site exactly. The record keeps
   `status: resolved`, one target and `compiler_target`. The fact ID does not change.
2. Two or more targets at one site of one caller give **one** record with
   `status: partially_resolved`, every scanned target in fact-ID order, the definition evidence
   of each target in `target_evidence_ids`, and the reason `conflicting compiler call targets`.
   `compiler_target` stays empty. Admission and Model therefore never derive an exact edge.
3. A target outside the scan counts as a candidate. With a scanned candidate, the record is
   partial with `candidates_truncated: true`. Without one, the written site keeps the reason
   `compiler call target is not one scanned definition`.
4. A receipt that does not link to one scanned caller leaves the written site with the reason
   `compiler call span does not link to one scanned caller`.
5. A written site with no receipt keeps the reason `no compiler call evidence`.

The existing FACTS fields carry the meaning. No new fact kind, permission or contract entry.

## Rejected alternatives

- **Pick the first target.** The set order would decide a binding. That is a false PASS.
- **One record for each candidate.** Each record would look like an exact call. Model would
  derive several resolved edges for one written operation.
- **A new fact kind for candidates.** `CallData` already has the targets, the count,
  the truncation flag and the target evidence.

## Limit

A partial record does not tell whether the targets are alternatives or several real calls of
one macro expansion. Both cases stay partial. A rule that needs one exact target gets UNKNOWN.
`docs/comparison.md` quotes the old reason for a measured run. That quote stays as measured.

## Tests

- `collection/collectors/rust/tests/unit/call_sources_tests.rs`: exact, conflicting,
  outside-the-scan, ambiguous anchor and unlinkable span cases.
- `collection/runner/tests/unit/rustc_facts_navigation_tests.rs`: a real `both!()`
  expansion keeps two candidates and no compiler binding. Without receipts every site has
  `no compiler call evidence`. Run with `make rustc-facts-e2e`.
