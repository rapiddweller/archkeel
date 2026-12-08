# Independent review: TypeScript function property writes

Reviewed `origin/cutover/compiler-fix-2` at `9fce17a2d51d975dcbab94d853fd9226411d3593`.
The change is in `native/typescript/src/outside_names.rs`; the real-Core path is
`outside_forms.rs` and `outside_names.rs`.

## Plants

**CONFIRMED** — A property write on a declared function stays local. The three parser tests pass:
`cargo test --locked -p archkeel-typescript-collector outside_names -- --nocapture`.
The compact generated-validator pattern also gives Core `PASS`, with no windows:
`function validate10(data) { validate10.errors = null; return true; }`.

**CONFIRMED** — Rebound, aliased, callback-parameter, computed-key, eval, block-function and duplicate
function-name plants do not give a clean `PASS`; the real Core reports `WINDOWS-ACCEPTED: FAIL`.
Command: `PYTHONPATH=tests uv run --locked python` using `tests/ts_validate.py::_validate` and the
fixtures described by those cases. The tests in `outside_names_tests.rs:32-57` cover parameter,
computed-key and eval forms directly.

**CONFIRMED** — A class method that writes a same-named outer function property does not create a
false window; Core returns `PASS` for the focused fixture.

**CONFIRMED** — The imported exported-function property write does not become a clean PASS. Core
returns `WINDOWS-ACCEPTED: FAIL` and records `Unbounded runtime operation in a scanned module` plus
`global access not decided` for `src/a/a.ts`.

## Finding: reflective writes through unknown parameters

**CONFIRMED — false clean window result.** `export function write(f) { Object.assign(f, {x: 1}); }`
and the equivalent `Reflect.set(f, "x", 1)` produce no runtime window. With a caller that invokes
`write(window)`, Core still reports `WINDOWS-ACCEPTED: PASS`; it reports a collection gap for the
caller’s global access and `REQUIRES: FAIL` for the fixture’s missing grant. Command:
`PYTHONPATH=tests uv run --locked python` with `tests/ts_validate.py::_validate`, the two functions,
and their caller. This is not a clean project PASS, but the window rule misses the unknown receiver.
`outside_forms.rs:402-455` only records reflective calls when the target argument is a free name.
The existing receiver tests say an unknown parameter stays a window (`outside_names_tests.rs:32-48`).
The implementation must cover these call forms or retain the window.

**CONFIRMED** — The full generated Studio AJV file is not a clean PASS: Core reports several runtime
windows and an unproven `require` call on its one generated source line. This does not show that the
function-property fix fails; the file contains additional runtime forms. The compact validator plant
isolates the property-write behavior.

## Verification

LOCAL VERIFIED: release Core counterexamples; 3 TypeScript collector unit tests passed.
CI-ONLY: none claimed.
