# Independent review: soundness plants

Reviewed `origin/cutover/compiler-fix-1` at `8b9d2219370925ce4020c9642c8523e717568812`.

## Result

**CONFIRMED** — The tested matrix cells produce the verdicts and holds described in
`docs/evidence/soundness-plants-2026-12-08.md`. Command:
`ARCHKEEL_REQUIRE_PREBUILT=1 uv run --locked pytest -q tests/test_cli_v6_python_own_state_matrix.py tests/test_cli_python_writer_sites.py tests/test_cli_v6_python_writer_approval_identity.py tests/test_cli_native_rust_facade_grants.py tests/test_cli_native_rust_selected_eq_edge.py`.
Result: 45 passed. This includes the valid PASS, named-class window (`escaped_write`), the proven
`NO-SECRET` violation beside that window (FAIL), both unresolved-call operator outcomes (`closure_call`,
FAIL without the grant; UNKNOWN with it), and approval rejection (`ambiguous_operation`,
`human_authorization_missing`). The symbol-port negative asserts the exact row
`a -> b:Y`, `missing dependency port`, at `crates/app/src/a/mod.rs`.

## Requested extra uncertainty plants

**CONFIRMED** — An unresolved function-pointer call beside an operator violation stays FAIL, with
hold `closure_call`. This is included in the command above:
`test_cli_native_rust_facade_grants.py::test_an_operator_violation_beside_an_unresolved_call_stays_fail`.

**CONFIRMED** — An import of `app.secret` remains FAIL after I added a committed `unscanned/extra.py`
with the same forbidden import outside scan root `src`. Command:
`uv run --locked pytest -q tests/test_cli_v6_python_own_state_matrix.py::test_proven_violation_with_an_incomplete_write_elsewhere_stays_fail`
with that temporary fixture addition. Result: 1 passed. The added file is outside the configured scan
scope; it does not create an UNKNOWN hold.

## Symbol-name mutation

**NOT CONFIRMED** — I tried both a by-name join in `tests/v6_tree.py` and an evaluator mutation that
matched a symbol without checking its module. Each build/test kept the negative plant green:
`test_a_symbol_port_at_a_parent_module_fails_without_a_binding` passed. The first change matches the
old writer logic from `b86d9dce4`; the second removes the module comparison in
`native/eval/src/requires.rs:339-347`. Thus I did not produce the requested false-PASS mutation. The
owner’s stated limitation remains: current operation naming prevents this test from isolating the
historical defect. The plant does assert its current FAIL row, but it does not prove mutation
sensitivity to a by-name join.

## Verdict interpretation

**CONFIRMED** — The `ci-rust-1` literal-call pin moving from UNKNOWN to FAIL matches the door/window
model. A literal target is a door only when the resolver binds it. An unbound call is a runtime
window; an unapproved window is FAIL (AD-2260 rules 1 and 3).

## Verification

LOCAL VERIFIED: release Core built; 45 matrix tests passed; both extra uncertainty plants passed.
CI-ONLY: none claimed.
