# AD-2665: An unapproved premise holds the rule

Status: accepted for the Eval boundary of owner decisions D1, D10 and D15.

## Decision

Eval makes a rule UNKNOWN when it needs a declared premise without an approved decision.
The rule hold names the premise kind. A contract declaration, including `decided_by`,
does not prove review or authorization. An approved window can still give
CONDITIONAL PASS, but it does not override an unapproved declared premise.
A proven FAIL remains FAIL and retains its cited site.
The premise hold remains visible beside a proven FAIL or an independent UNKNOWN hold.

The frame carries the UNKNOWN and its rule hold. It does not present the
unapproved declaration as a passing premise. AD-3635 extends Shell admission to independently reviewed external users.
An unreviewed declaration still holds the rule.

## Rejected alternatives

- Treat `decided_by` as approval: it is only contract text, not identity proof.
- Relax Shell admission: that accepts a claim the core cannot establish.
- Return PASS: the missing authorization does not become evidence.

## Limit and check

The owner has not authorized the exact `rust_type_reach` premise. Approval of a
declared premise needs a separate human decision and a typed authority record.
This change does not invent that record. `native/eval/src/decide.rs` checks
unapproved Rust and static-page premises, approved windows and FAIL precedence.
The raw core and strict Shell replay of `P-rust-story` check UNKNOWN without an
approval, UNKNOWN with an independent hold, and FAIL with a cited SITE and a premise hold.
