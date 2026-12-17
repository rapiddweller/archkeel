# AD-2898: Preserve Rust navigation coverage

**Status.** Proposed for review. Amends AD-4412.

The code index transfers the source text from the module walk into the analyzer
plan. The graph must not select different bytes or omit a file after a second read.
An unreadable module gives a navigation limitation.

The producer checks written sites against the answers. An answer with no
definition differs from a missing answer. Missing answers give a limitation with
the number of sites and the first location. Eval receives no new target evidence.

`analyzer_tests.rs` changes a file after the walk and checks a parenthesized call.
