# AD-2901: Load included Rust sources for navigation

**Status.** Proposed for review. Amends AD-4412.

An included item can hide a dependency. The Rust scanner records literal paths
from `include!`. The source tree enforces read limits and path containment.
The analyzer plan includes the text, even when the file has no `.rs` suffix.
Only rust-analyzer expands the macro. A failed expansion limits navigation.

An included definition without a scanned declaration gives no candidate.
The verification gap stays open. `analyzer_tests.rs` checks the shadowing item
and a missing built-in macro.
