# AD-2695: Review one complete class of receiver writes

Status: proposed for #2647 and #2695.

Receiver syntax does not prove which object receives a write. A general
exemption hides real dispatch. Separate decisions for a thousand writes
repeat the same premise. A selector alone would also approve new code.

## Decision

One `declarations.window_patterns` entry can state one premise for a finite set
of operations (AD-1820). It never covers a future write. The existing single
`site` form keeps its meaning.

The first class has `window_kind: python_writer` and `site.cause:
own_state_not_proven`. The Python collector marks an `escaped_write` on an
unproved method receiver. Eval uses that mark, not the diagnostic text.
The model assigns `site.component`. An unresolved owner cannot match.
Foreign writes, module writes and other window kinds are outside the class.

`site.sites` holds every exact `ReviewedSite` in the component for this cause.
Sort by path, witness, then caller. For a Python writer the witness contains
the operation anchor, normalized statement and affected modules (AD-2648).
`site.set_digest` is SHA-256 of this array as compact UTF-8 JSON with sorted
object keys. The existing `entry_digest` binds the entire entry except itself
with the same encoding. This includes the set, selector, rationale, premise,
author, decision role and reviewer.

## Authority and failure

1. Call `windows(component="io", draft_own_state=true)`. Follow `next_cursor`.
2. Concatenate `site.sites` in page order. A page alone is not a class.
3. Send `op: add_window_class`, `id`, `premise_id`, `rationale` and `site`
   to `contract_edit` at the current revision. The Writer checks the set
   digest and writes an agent proposal with empty `approved_by`.
4. An architect checks the premise and all sites, sets `decided_by` to
   `architect`, supplies `approved_by` and recomputes `entry_digest`.
5. Obtain the independent GitHub review of that digest (AD-3580).
   Rescan. Only Eval applies the review.

An unreviewed entry leaves every site open. Eval needs a complete linked
inventory. Never resolve identical operations by position (AD-2260).
One ambiguous operation blocks the class. Duplicate classes and overlapping
site keys are invalid. A new overlap at run time is ambiguous.

Eval compares the entire current set before applying any decision.
A new, lost or changed witness reopens the class. The pattern's `delta`
lists added and removed witnesses, even if the last member disappeared.
A replacement appears in both lists. Each approved window keeps its own
identity, location and `approval.pattern_id`. Its rule can rely on the
premise only as a conditional result. Other failures and gaps remain.

## Limits and undo

The premise accepts risk. It does not prove receiver identity, absence of
descriptors, or safety of callbacks, subclasses or future callers. A change
outside the bound witnesses need not change the set. Review the premise
against the scanned revision. A different class needs its own typed
collector evidence and an explicit decision.

To withdraw a decision, remove its pattern and rescan. To return to single
reviews, replace the class with independently reviewed exact entries.
Older readers reject the class form. Withdraw those entries before a downgrade.

## Checks

`window_approval_tests.rs` changes membership, witnesses, review and coverage.
`tests/test_mcp_window_class.py` checks two components, unrelated writes,
partial pages, duplicate entries and attempted self-approval.
