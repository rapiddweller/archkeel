# AD-2190: Rust doors read written compiler sites

`complete_requires` and `interface_boundary` use the written sites of each
verified Rust build. A named path uses the compiler binding at the provider
the caller names. A local alias delegates to its binding site. Each qualified
suffix still needs its own check. A re-export is also a site of its provider.
Only a public re-export at the library root checks its destination publication.

A method, overloaded operator, or field selector uses its compiler-resolved
owner. An operation on a nominal type uses that type's definition identity.
A selected implementation in another component needs a separate permission.
A blanket implementation has no nominal owner for its type parameter.
The compiler's stable definition hash includes the crate identity.

A component grant covers operations on identities that the component owns
or publishes. A re-export publishes the same compiler identity as its
definition. An unlisted re-export does not cover an operation. A `through`
restriction also has to match the identity. A whole-module publication
covers its exposed entries. A factory does not publish the type it returns.

The compiler inventory comes from items in the active build. Hygienic spans
retain the source tokens inside a macro expansion. A source location without
a reliable origin or an operation without a unique owner keeps the rule
UNKNOWN. A violation from a verified build wins over a missing proof.

The compiler facts use the existing Rust build verification and worker
boundary. A request for compiler facts without a verified build cannot prove
PASS. Other collectors and lexical-only requests retain their existing rules.
The matcher reads bindings and sites for each configuration. The scope reads
only the receipt for the typed rule. The graph owns the stored configurations.
`unused_public` uses the same resolved sites to find written users. When every
selected item has a known user, a proved caller and implementation pair cannot
change that verdict. Its runtime window stays in the inventory.
The same physical edges still feed cycles and forbidden dependencies.
Their collector reads selected calls and agreed operands through borrowed
iterators. The type-reach component owns the stored facts and indices.
Execution windows and hygiene use their independent facts.

This decision supersedes the operand receipt of AD-2080 and the possible
publication route of AD-1136 for these two rules. It supersedes the use of
AD-428, AD-604, and AD-608 route hops to judge compiled Rust sites.

## Amendment (2026-12-07): a proved edge replaces a syntactic gap

Since AD-3426 one path gives the compiler evidence of a Rust scan. The compiler binds each method call,
each macro expansion and each derive to its item, so a receiver form that the old syntactic scan
could not prove is a proved written site. The rule reads FAIL with the site as evidence, not
UNKNOWN. Each case below was read: the cause of the row is `forbidden dependency` or
`dependency cycle`, not `incomplete scope`, and the call is real (Cargo fails in `a` when `mod b;`
is deleted). A call through a generic parameter reaches the trait that bounds it, a door at the
trait and not the inherent method in `b`: PASS. A site that no build keeps (`cfg(any())`) is no edge.
A form that rustc leaves unbound keeps UNKNOWN.

The tests that changed their expected verdict by this amendment (file, case, old, new):

- `test_collector_false_pass_rust_local_receiver.py`: the table `PROVED` (local type `alias`,
  `receiver-form`, `deref`: FAIL; local type `generic`: PASS; closure forms `let s = s`, `&&S`,
  `cfg(unix)`: FAIL; field forms `generic`, `generic-default`, `alias`, `cfg-field`, `receiver-form`,
  `macro-struct`, `deref-base`, and `deref-field`: FAIL), all UNKNOWN before.
- `test_collector_false_pass_rust_macro_receiver.py::test_a_macro_can_hide_a_written_type`
  (`local`, `local-after`, `closure`, `field`): UNKNOWN to FAIL.
- `test_collector_false_pass_rust_param_receiver.py::test_a_form_of_the_proof_review_keeps_its_gap`
  (`macro-use-rename`, `macro-of-dep-outside-roots`, `proc-macro-rebinds`, rule `NO-A-TO-D`):
  UNKNOWN to FAIL; the rule `NO-A-TO-B` stays UNKNOWN. `cfg-on-statement`, `cfg-on-match-arm`,
  `cfg-on-block-expr`: `cfg(any())`, UNKNOWN to PASS.
- `test_collector_false_pass_rust_impls.py` (`test_the_gap_of_an_allowed_pair_stays_when_the_edge_closes_a_cycle`,
  `test_pair_gaps_that_may_form_a_cycle_give_no_pass_for_a_cycle_rule` (2 cases),
  `test_pair_gaps_that_may_form_a_component_cycle_give_no_pass`): UNKNOWN to FAIL.
- `test_collector_false_pass_rust_probes.py::test_a_cargo_declaration_does_not_prove_a_written_door`
  (`a proc-macro crate builds the path from a string`): UNKNOWN to FAIL, because rustc expands the
  derive and binds `::base_crate::make()` in `app`.

The unbound invocation of a generic callback is a different decision: AD-2616 keeps it a hold.

## A path through `super` (#3121)

Rustc resolves `self`, `crate` and each name of a written path. It leaves each `super` segment
open. The driver recorded no use for the item after an open segment and gave no gap, so a child
that must not use its parent read PASS.

- The driver computes the module of each `super` segment: the parent of the module that the path
  has reached. The next name is a use of that module, as after `crate::a::`.
- Rustc resolves the next name. The computed module must bind that item, as its own item or as an
  import. If it does not, the use is unresolved and the rule is UNKNOWN. A nightly `macro` item
  reaches this case: there `super` means the parent of the macro, not of the caller.
- An import through `super` also keeps the use of the module that defines the item, as before.
  This record can only add a use.
- An import of the module itself uses that module: `use super as par;`, `use super::{self as par};`,
  `use crate::a::{self};`. Its last segment is `super` or `self`, and rustc resolves it to the module.
  The use counts also when no code uses the new name.
- `Self::` and a visibility such as `pub(in super::super)` name no item of the parent.
- The digest of the driver source is part of the cache path of the compiler facts, so no fact of an
  older driver is read again. The receipt format does not change.

`tests/test_cli_native_rust_super_path.py` holds the forms and the counter-examples.
