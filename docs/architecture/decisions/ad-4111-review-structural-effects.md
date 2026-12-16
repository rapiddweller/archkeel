# AD-4111 Review structural effects at the boundary

Status: Approved by the architect, December 2026. This amends AD-4104 and AD-4110 for structural roots.
Roots without a mode retain the global approval rule.

## Decisions

* Eval keeps all runtime sites. An open site without a proven bound holds
  WINDOWS-ACCEPTED at UNKNOWN. A proven violation of a declared rule still fails.
  An inventory can be complete while the effect of a site is unknown.
* An observation needs complete collection, a nonempty set of measured modules
  and a stated edge, symbol or module effect outside every rule read set.
  The run and the inventory use the same set of exclusions. Keep global effects,
  runtime loads, layout effects, missing modules and UML comparisons conservative.
  A missing link alone proves nothing. An approval remains a premise.
* A publication permits use. A missing consumer of a public entry produces an
  interface.usage_unknown note. Keep planned entries, required grants, explicit
  unused-public rules, signature commitments and unresolved routes binding.
  A private helper or an absent consumer does not authorize access.
* The Rust collector can bound a schema extension when its data parses as JSON
  and the existing registry proof resolves the locked serde_json macro.
  Reject executable arguments, shadowing and unknown versions. Keep the
  unobserved endpoint rule for every unresolved expansion.
* Report relates findings only for the same consumer, provider, source, target,
  binding, facts and evidence. Each rule must occur once. The related_crossings
  rows reference the original findings by ID. They carry no separate verdict.
  The original findings retain reasons, locations and contract references.

## Contract review

FACTS publishes evidence-identity for evidence_id and stable_id, and digests for
sha256_hex and source_digest. Each consumer retains exact selectors. The split
does not publish the fields of ImportData or the internals of Facts. Keep every
declared signature. A single or absent repository consumer cannot waive a guarantee.

Core needs HygieneRows.observations to publish optional usage notes. Report needs
Inventory.observations to preserve the exclusion proof in window_inventory.
These two proposed reads require architect review. They grant no writes.

## Alternatives and checks

Automatically granting every observed member would hide private access.
Requiring every published operation to have an importer would reward coupling.
Suppressing all macro gaps would hide a call in a schema extension.

Run tests/test_cli_python_defaults.py for the private refactor, two independent
crossings, a narrow grant and an unbounded write. The Rust tests
schema_extensions_require_literal_data_and_a_locked_macro and
only_a_window_that_can_change_the_selected_edges_links_the_rule exercise the
evidence boundary. Structural validation cannot prove functional behavior.
