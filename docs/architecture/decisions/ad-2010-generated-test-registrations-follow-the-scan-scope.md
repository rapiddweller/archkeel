# AD-2010: Generated test registrations follow the scan scope

**Status.** Accepted.

**Decision.** When the scan excludes tests, separate a verified, generated libtest registry
from the ordinary compiler facts of its `--test` unit. Bind each entry to the generated descriptor,
its wrapper closure, and the written test that the wrapper calls. The compiler unit supplies the
configuration. Keep a receipt with the item and source file. If the registry or any entry does not
match, keep all facts of the unit.

Keep written bodies, including test helpers and code built under a supported `harness` feature.
That feature does not admit Cargo's generated `--test` entry point. Keep the generated registry
when the scope includes tests.

**Binding.** Filter before ordinary and test facts merge. This keeps contributions that other
bodies also make. Cache the two scopes separately. The reader refuses a test-excluding build for
a scan that includes tests. Test-excluding facts use schema 2, which older readers refuse.
Earlier compiler facts with no scope field stay conservative.

**Alternatives.** Keep the current merge and remove `TestFn` by type name: this loses real uses
of libtest. Drop all test units: this also loses written bodies and test-build vetoes.
Use a feature name to decide whether tests run: a supported feature and Cargo `--test` are
independent inputs.

**Limit.** The proof covers the standard builtin test registry of the pinned rustc. Keep custom
runners, re-exported entry points, and compiler forms that do not match.

**Checks.** `tests/test_collector_false_pass_rust_registration_scope.py` runs a real registered
test, keeps an injected library callback and a formatted and dropped error open, and keeps a
test helper called by a production feature. It also checks a re-exported registry and cache reuse
across scopes. `native/rust/src/type_reach_tests.rs` checks the reader's scope binding.
