# AD-2902: Keep shadowable Rust call targets open

**Status.** Proposed for review. Amends AD-4412.

An unexpanded procedural macro can add an item in its module. That item can
take precedence over a name from the extern prelude or a glob import.
The producer uses the existing expansion proof and the written call scope.
It withholds the candidate when the first name can change and records
`an unexpanded macro can add a shadowing item`.

The producer does not assume that a missing expansion is harmless. It preserves
compiler evidence. `analyzer_tests.rs` checks a dependency, a glob, a local
function and a separate module.
