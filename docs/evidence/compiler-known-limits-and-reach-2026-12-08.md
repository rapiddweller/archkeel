# Compiler and collector: known limits, hosted facts, and the Reach file list (2026-12-08)

## Known limit register

| Id | Limit | Direction | Plants | Decision |
|---|---|---|---|---|
| KL-1 | AD-2403: the impl of a trait in a third module is judged as a caller crossing. AD-2403 says it is not a caller door. | false FAIL (sound) | `tests/test_cli_native_rust_inherent_owner.py` (FAIL); `tests/test_cli_native_rust_facade_grants.py::test_the_operator_of_a_type_written_through_its_facade_is_decided_by_the_port_of_the_type[impl in a third module]` (FAIL); `tests/test_cli_native_rust_selected_eq_edge.py::test_a_module_port_covers_the_selected_impl` (FAIL) | Accepted by the owner. The narrow rule (drop the impl crossing for an operator or a method call with no written path to the impl module) was built and reverted: it broke 48 tests. The `tests/test_collector_false_pass_rust_orphan_impl.py` plants expect FAIL for an operator and a bound `From` path under a forbidden rule on the impl module. |
| KL-2 | An operand that reaches an operator or a call through a parameter or a field has no written path to its facade (no value flow, AD-2260 rule 6). | UNKNOWN, never PASS | `tests/test_cli_native_rust_type_port.py` (`read(Alias) == ""`, `copy(Alias)`, `holder.value == Alias`) | Precision limit. |
| KL-3 | Own state is proven only by a name-based presence check. A class that another module names, a class with a subclass, and a class in a module that reads `getattr`, `vars`, `type(x)`, `__class__` or `__dict__` is not proven. The window text does not name the cause (no gap field). | window (sound) | `tests/test_cli_v6_python_own_state_{writes,exposure,super,adversarial}.py` | Accepted (owner steering 2026-12-08). The shop repository `self._root = root` is such a window. |

## Hosted facts (PR gate runs `62e414362`, `4e8d348be`)

- `tests/test_collector_false_pass_rust_serde_dispatch.py` (2 tests) failed in `Tests: collectors` with `cargo check failed in the default configuration`: the cargo registry cache lacks the crates of `tests/rust_serde_dispatch.lock`. The two tests now read NOT RUN with the missing crates named.
- `a_proven_registry_derive_exposes_its_forbidden_helper_edge` is not among the failed tests of these runs. The core job found its crates (the workspace build fills the cache). Locally it fails loudly with the cargo message when the cache is missing: `native/core/src/scan_tests.rs`, `lock()`.
- `rust_tests::the_native_workspace_collects_without_a_shell_reply` failed in those two runs (`the core cannot read the contract .archkeel.json`). It passes on `cutover/v6` after the integrator's change of the root contract (checked locally).

## Reach: collector file list (only the collector side; keep what doors and windows still need)

No retired Reach computation is left in `native/rust` or `native/collect`: the file names keep the word.
Proposal for `legacy-1`:

| File | Verdict | Reason |
|---|---|---|
| `native/rust/src/type_reach.rs`, `type_reach_facts.rs`, `type_reach_written.rs` | KEEP | They read the compiler receipts and give the written inventory (AD-2594). The name is old; a rename is a separate change. |
| `native/collect/src/outside_reach.rs` | KEEP | A foreign (non-member) crate on the path of an edge holds the rules UNKNOWN: a window input. |
| `native/collect/src/rustc_facts*.rs` | KEEP | The compiler matrix and the receipts. |
| `native/rust/src/collect_reach_tests.rs` | KEEP, rename later | Tests of the written inventory; the name only is old. |
| Refusal text `type reach not allowed by the operator` (`native/collect/src/rustc_facts_preparation.rs:23`) | KEEP | Tests and `fixtures/matrix.json` assert the text. |
