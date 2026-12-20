# AD-4441 Count static targets separately from verification evidence

A navigation query asks which declaration a written call refers to.
Verification can require stronger evidence. A link to a method declaration
does not identify the implementation that runs.

Report counts a call once in `statically_resolved_calls` when it has a target
and the existing projection accepts it as `resolved` or `source_candidate`.
The latter includes a unique analyzer link or a TypeScript signature with one
indexed target. The `source_candidates` count is a subset of this total.
An ambiguous, missing or unverified link contributes no static target.
Count before grouping by file so an absent position cannot change the total.
Keep incomplete coverage visible. No link changes a verdict.

The Code store carries the count in format 29. MCP returns it in coverage.
Keep the existing resolution, binding and reason for each call. Normal scans
do not request compiler facts. Only the explicit operation can request them.

## Count the declaration independently of the caller

Format 30 invalidates snapshots that lost a verified navigation target when
the caller was absent. Count a written site once per part. Require a unique
indexed declaration and retain the evidence that supports it. A module can
locate a site but cannot act as the calling function. Return a null caller
and report `missing_caller` on an incomplete path. Keep a second call on
the same line if its fact ID differs.

The Code profile can add declarations that hide a production target.
If the same call has an indexed target in only one profile, the Code
view uses its own observation. If both profiles identify different
declarations, keep the site and report the disagreement without a path.
Report compares target IDs from the Store index. Base keeps its evidence
and its verdict. A body digest
requires one evidence ID and a valid range for that ID.

Read file coverage from the typed inventory. An empty call list means zero
observed calls. An absent list means the count is unknown. The reduced
topology omits calls and cannot answer this question. Read the body spans
from each part's symbols and evidence before computing digests.

The Rust collector records private implementation bodies as callers under
[AD-351](ad-351-the-rust-collector-reports-definitions-and-never-invents-one.md).
They cannot supply either endpoint of a compiler witness. A trait method
declaration still says nothing about runtime dispatch. An unverified or
ambiguous navigation candidate supplies no target.

The Code projection tests cover a missing caller and conflicting part IDs.
The path tests cover a module with a location and no callable. The collector
tests cover generic implementations, nested closures and compiler witnesses.

## Preserve written evidence across profiles

Store format 34 invalidates Code views that replaced direct written evidence
with an analyzer candidate. Report asks Store to compare the part-qualified
call ID, caller, target and ordered evidence. A candidate can corroborate an
existing written call only at the same site with the original expression
proof. The analyzer witness remains in Code. A missing caller, different
endpoint or incomplete proof prevents this reuse. Numeric location IDs stay
local to each store.

Source owns the queries for calls, definitions, graph patterns and binding
changes. Code supplies typed requests and pages the results. Only the Source
parser imports the optional Cypher grammar and runtime.

Whole graph records include the identities from the store columns. A reverse
traversal preserves the stored source and target. A gap keeps its original
fact_id alongside the graph ID used by HAS_GAP.
The name in a whole node is its stored qualified name. The name selector
uses the display name when present.
