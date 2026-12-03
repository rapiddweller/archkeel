# AD-3002 Rust module paths do not confuse functions

**Status.** Proposed. Addresses #28 and #29.

**Reason.** A Rust module and a function can have the same name.
The function does not bind the first segment of a module path.
The Rust collector counts both names and reports an unknown module route.

**Decision.** Follow the existing module or use binding when its only other declaration is a
module-level function in the same scope. Keep the route unknown when an unread macro or another
concern can change that scope. A block-local use does not establish a module-level binding.

**Rejected.** Do not rename the checked code. Do not ignore competing type-namespace bindings.
Do not merge distinct evidence locations.

**Limit.** The scan still reports other forms of ambiguity and incomplete macro coverage.

**Checks.** `native/rust/src/modules_tests.rs` checks module and use bindings alongside functions.
It also checks competing bindings and unread macro and attribute cases.
It checks that a block-local use cannot bind a path outside the block.
