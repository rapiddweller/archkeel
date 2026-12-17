# AD-4150: Eval compares the compiler shape of TypeScript types

**Status.** Accepted. Implements the owner direction that a collector uses its external library and
that no component re-implements what the library provides.

**Decision.** The TypeScript collector already reads each written type with `tsrs` and publishes it as a
`TypeShape`. Model now carries that shape for parameters, returns, fields and constants.
Eval compares the declared type with the shape. Eval no longer parses TypeScript type text.

1. Eval compares a declared name with the symbol that the compiler bound. It never compares the written
   text. A name with an unproven binding gives UNKNOWN with its cause.
2. A form that the collector does not represent arrives as a name with the cause `unsupported_form`.
   The result is UNKNOWN, never a guessed difference.
3. The collector extends its mapping where the old text parser had a result: `readonly` arrays,
   tuples, `Array`, `ReadonlyArray`, `Record`, `Map` and `ReadonlyMap` with a proven library binding.
   `void` is a scalar of its own, because `string | void` is no optional value. `never` is no longer
   "nothing".
4. `Family::Tuple` marks a type with a fixed number of positions. A `Sequence` has one element type.
5. The text of a type stays in Model for Python, Rust and the wording of a finding.
   The TypeScript comparison never reads it.

**Verdicts.** 66 written forms on 6 surfaces (parameter, return, async return, raw async return,
field, constant) against 22 declared types: 8184 comparisons on `main` and on this change.
No PASS and no FAIL was lost. These results changed:

- `[string, ...number[]]` and `[string, number?]` against a declared type that is no tuple:
  UNKNOWN to FAIL (117 each). The text parser did not read `?` and `...`. A tuple is a proven other type.
- A declared `Function` against a written `Function`: UNKNOWN to PASS (5). The compiler binds the library type.

A written name that the compiler cannot bind is UNKNOWN. `JSX.Element` without React types was PASS
by text. It is UNKNOWN now with the cause `annotation form not mapped`.

**Rejected.** Keep the text parser as a fallback. It would keep a second authority for the same
fact and let a guess become PASS. Publish `Defined` without a citation for a definition that the scan
does not hold. That changes the completeness that the Explorer reports. It needs an architect decision.

**Tests.** `signature_shape_ts_tests.rs` (comparison table), `signature_shape_ts_eval_tests.rs`
(Model to Eval), `written_types_are_published_as_checked_shapes` (collector),
`test_cli_contract_typescript_e2e.py` (CLI, including the unbound name).
