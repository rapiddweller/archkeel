# Window groups by demonstrated cause (2026-12-08)

Source: a local `make self-check` on `cutover/v6` at `77c0384a7` (446 windows in `WINDOWS-ACCEPTED`), and a second run after the change `8d261bf03` (91 windows). The window rows, their evidence places and the source text at each place were read from `result.json`. The self-check verdict stays FAIL.

Classes: **a** wrong classification, **b** provable static binding exists, **c** missing evidence (a gap, not a window), **d** unnecessary dynamic operation in our code, **e** legitimate runtime operation: needs a named approval by a person other than the author.

| Group | Count before -> after | Example | Class | Owner | Fix size |
|---|---|---|---|---|---|
| G1 Generated AJV validators: `validateN.errors = [...]`, `validateN.evaluated = {...}` (a property write on a declared function) | 355 -> 0 | `studio/src/api/map-page-validate.ts:3` | a | TypeScript collector (`outside_names.rs`) | done: `8d261bf03`, 1 function, 3 tests |
| G2 Generated AJV validators: `evaluatedN.props/items = ...` (alias `const evaluatedN = validateN.evaluated`) | 35 -> 35 | `studio/src/design-interface/contract-validate.ts:3` | b | TypeScript collector | medium: needs the proof that every write of `validateN.evaluated` stores a fresh object literal (a set of property writes per function). Not built. |
| G3 Generated AJV validators: `vErrors.length = n` (`let vErrors`, rebound with `null` or `[err]`) | 12 -> 12 | `studio/src/api/map-page-validate.ts:3` | b | TypeScript collector | small to medium: the receiver is fresh if every assignment stores a literal or `null`. Not built: it needs a proof over all assignments. |
| G4 Generated AJV validators: `require("ajv/dist/runtime/...")` (Unproven or shadowed require call) | 2 -> 2 | `studio/src/api/map-page-validate.ts:3` | c | TypeScript collector (resolver) | the package is not resolved through a written path; evidence of `node_modules` is missing |
| G5 Studio code: `setTimeout(done, 100)` (the callback is a parameter) | 1 -> 1 | `studio/src/uml/layout-engine.ts:12` | d | Studio | rewrite so that the callback is written in place |
| G6 Studio code: `loaded.current = value` (a property write on the result of `useRef`) | 1 -> 1 | `studio/src/application/useContractDraft.ts:24` | e | Studio, named approval | no proof of the receiver |
| G7 Python own state: `self.x = v` in `__init__` and methods of classes that another module names or that have a base class of another module (KL-3) | 31 -> 31 | `src/archkeel/cli/core_contract.py:111`, `src/archkeel/explorer_map.py:56`, `tools/studio_ui.py:208` | e (known limit KL-3, accepted by the owner on 2026-12-08) | Compiler (own state, AD-2260 rules 6 and 10) | design: a class named in another module is not proven. The window text does not name this cause. |
| G8 Rust: an erased `&mut dyn Write` handed on | 6 -> 6 | `native/core/src/main.rs:99, 110, 140, 163, 164, 168` | d | Core (`main.rs`) | small: make `out` a generic `W: Write` |
| G9 Rust: `thread_local!` under a test feature | 3 -> 3 | `native/eval/src/lib.rs:262`, `native/contract/src/contract.rs:18`, `native/eval/src/construct_match.rs:28` | a (cause read from the code, not proven by an experiment) | Compiler (`tools/rustc-facts/src/written_handovers.rs`) | small: the macro expansion hands a function value to `LocalKey`; the probe does not read it as written. Needs the probe on the Compiler channel. |

Total before 446 = 355 + 35 + 12 + 2 + 1 + 1 + 31 + 6 + 3. After: 91.

## Top three shared causes by count (before the change)

1. A property write on a declared function object (G1): 355 of 446. Removed by the producer change.
2. Own-state writes of Python classes (G7): 31. Accepted limit KL-3. No change here.
3. A property write on an alias or a rebound local of generated AJV code (G2, G3): 47. Not built: it needs a proof over all writes of the receiver. Heuristics are refused.

## Generated provenance and completeness

The AJV validators stay standard generation: no exclusion, no heuristic, no blanket approval. The change in G1 does not read the provenance: a hand-written module with the same form gets the same result. What remains in G2 to G4 (49 windows) is open evidence, not an approval.

## Controls of the change `8d261bf03`

- Valid: a property write on a function declaration, a function value or a generator is no window (`outside_names_tests.rs`).
- Violation: a rebound name, two declarations of one name, a parameter, an alias read from a member, a call result, a computed key and a name inside an `eval` scope stay windows.
- Mutation: with `function_declaration` removed from the shown kinds, the valid test fails.
