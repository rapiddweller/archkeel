# AD-2899: Keep Rust closure callers in code navigation

**Status.** Proposed for review. Extends AD-2897 and AD-4412.

The Rust code index can know a call target inside a closure and still lack
the caller. The syntax walk now records the closure as a private function.
Its qualified name includes the enclosing callable and the closure's source
line and column. The existing FACTS `lexical_parent_id` links it to that
callable. Nested closures keep each parent. Moving the closure can change its ID.

Keep written calls as the input. The analyzer's incoming calls can include
a function value or assign a closure's call to the enclosing function.
Neither establishes that the enclosing function made the call.

Only a unique scanned parent can supply the lexical link. An async block
or a nested item interrupts the caller chain. Target ambiguity stays visible.
Verification keeps the deferred call unresolved. No new grant is required.

`analyzer_tests.rs` checks lexical parents, deferred calls and target ambiguity.
`calls_tests.rs` checks verification. `test_mcp_code_analysis.py` checks
both query directions through SQLite, including two calls on one line and
a bare function value.
