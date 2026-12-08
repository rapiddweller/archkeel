# Proposal: Python signature conformity (needs the owner's decision)

Status: PROPOSAL. Not authorized. Do not merge code that depends on it before the owner decides.

## Three things, three names

| Name | Source | Owner |
|---|---|---|
| Declared signature | the `signature` of an operation in the contract | Contract (`node6.rs`) |
| Measured signature | written parameters and return annotation text of the function | FACTS `CallableData`, Python collector; Model `Entity.signature` |
| Enforced conformity | the verdict that the two agree | Eval |

Studio and the CLI show these. They never map or compare types.

## Where the hold is bound today (evidence)

1. `native/contract/src/node6_semantic.rs`, `holds_of`: a `Hold` for each declared signature field (`Fate::Held("S8 ...")`, `node6_bridge.rs:40-41`).
2. `native/core/src/hygiene.rs`, `check`: one row `hygiene:<capability>:<path>` for each capability, as `Unsupported::Hygiene`.
3. A hygiene row is one named UNKNOWN row. The other rules keep their own verdict. Test: `scan_v6_tests.rs`, status `("UNKNOWN","PASS")`. Only the run status is UNKNOWN (AD-2260 rule 9).
4. Every hygiene row is an UNKNOWN hold. `dual_run.rs:317` adds them to `named.rules`. No hygiene row can be FAIL.

So the hold is already limited to one row. The problem is that the row is unconditional: it exists for every declared signature, whether or not it can be measured.

## Proposal

### A. New rule kind `signature_conformity` (the contract root declares it)

A FAIL needs a violation. A violation belongs to a rule. Item 4 above shows hygiene cannot give one.
This is a new rule kind: it needs the owner's decision.

- With the rule: Eval decides each typed operation of the scope. The S8 signature hold of an operation is retired when the rule covers it.
- Without the rule: the hold stays as today (a typed signature is declared, not enforced).
- Scope of a gap: only this rule reads UNKNOWN. Other rules are not held (AD-2260 rule 12).

### B. Verdicts

| Case | Verdict |
|---|---|
| Declared and measured signature agree | PASS |
| A parameter name, order, default or type differs, or the return type differs | FAIL, one violation with the place (`interface.operation`, parameter) |
| The collector cannot measure, or a form is not mapped | UNKNOWN, with the named missing evidence |
| The language has no signature evidence (TypeScript, Rust, Dart) | UNKNOWN: `signature evidence is not measured for <language>` |
| A FAIL of the same rule elsewhere | FAIL (FAIL > UNKNOWN) |

### C. New finding codes

Closed enum `GapKind`: `native/facts/src/reason.rs` (`closed!`), `schema/archkeel-core-frame-2.schema.json` (list at lines 975-1000), `src/archkeel/cli/_gap_kind.py`.

| Code | Carries | Text starts with |
|---|---|---|
| `signature.mismatch` | the violation detail of a FAIL row | `Python signature text compared:` |
| `signature.unmeasured` | the hold reason of an UNKNOWN row | `Python signature text not compared:` and the cause |

Wording: the text says "signature text compared". It never says "types verified". A text comparison does not prove run-time types.

### D. Mapping: declared type to Python annotation text

The comparison is on the annotation as written (`CallableData.returns`, `Parameter.annotation`). It strips quotes of a forward reference. It does not resolve imports or aliases.

| Declared | Python annotation accepted |
|---|---|
| `bool` | `bool` |
| `integer` | `int` |
| `number` | `float` |
| `text` | `str` |
| `bytes` | `bytes` |
| `unit` | `None` |
| `{"list": X}` | `list[X]`, `List[X]` |
| `{"optional": X}` | `X \| None`, `Optional[X]`, `Union[X, None]` |
| `{"map": [K, V]}` | `dict[K, V]`, `Dict[K, V]` |
| `{"tuple": [A, B]}` | `tuple[A, B]`, `Tuple[A, B]` |
| declared type `Name` or `component.Name` | `Name`, or a dotted name that ends in `.Name` |
| `{"result": [T, E]}` | not mapped: Python has no declared error channel |

Any other form (`Any`, `Callable`, `Literal`, a `Union` of two or more types, a `TypeVar`, a string that is not a name) is UNKNOWN: `annotation form not mapped`. It is never a mismatch guess.

### E. Parameters and flags

1. The receiver (`CallableData.receiver_parameter`) is not a declared parameter.
2. Declared parameters match the measured ones by name and order.
3. `omittable: true` needs a default. `omittable` absent needs no default.
4. `*args` and `**kwargs` are UNKNOWN: `annotation form not mapped`.
5. A missing annotation is UNKNOWN: `annotation missing`.
6. `signature_complete: false` is UNKNOWN: `the collector did not read the whole signature`.
7. `async` matches `CallableData.is_async`.
8. `errors` is not compared. It stays declared intent, and the frame says so.

### F. Owners and steps

| Step | Owner | Content |
|---|---|---|
| 1 | Contract | typed declared signatures leave the bridge: a list of `(component, interface.operation, binding, Signature)` |
| 2 | Model | relate a binding `module:Name` to `Entity` (qualified name) and its `Signature`; no mapping here |
| 3 | Eval | `signature_conformity` rule: the mapping table D, the comparison E, the verdicts B |
| 4 | Report/frame | the two codes C; wording |
| 5 | Facts | no new field if `Param.annotation`, `default_known` and `returns` suffice (they do today) |

### G. Tests (real Core, Python)

1. A valid typed operation: PASS.
2. A parameter type changed in the code: FAIL `signature.mismatch` with the place.
3. An unmapped annotation form: UNKNOWN `annotation form not mapped`.
4. A missing annotation: UNKNOWN `annotation missing`.
5. A FAIL of another rule beside an UNKNOWN row stays FAIL.
6. TypeScript, Rust, Dart: UNKNOWN naming the language, only this row.
7. Mutation: remove the comparison, and test 2 turns red.

## What is done and what is not

Done (`5cdf6d275`): SM6, SM8 and SM15 type-reference checks at load. They are declared-contract checks, not conformity.
Not done: steps 1-4 above. They need the owner's decision on A (new rule kind) and C (two new frame codes). The candidate is PARTIAL for typed public operations until then.

## Interfaces between steps

The Contract publishes the declared signatures as typed data. Eval and the Model read them. Nobody re-reads the JSON.

| Item | Where | Rule |
|---|---|---|
| `DeclaredSignature { component, operation, binding, parameters, returns, is_async }` | `archkeel_contract` (`node6_signatures.rs`) | Only an operation with a `signature` is listed. `operation` is `interface.operation`, or `Type.method` for a method. |
| `DeclaredParameter { name, ty, omittable }` | same | `omittable` is `false` when absent. |
| `DeclaredType` (`Name`, `Optional`, `List`, `Map`, `Result`, `Tuple`) | same | `Name` holds the text as declared: a builtin, `Name`, or `component.Name`. |
| `ContractTree::signatures()` | `policy/tree.rs` | Filled for a marker-6 tree, in tree order. Empty otherwise. |

Step 2 (Data owner, Model): relate each `DeclaredSignature.binding` (`module:Name`) to an `Entity` and its `Signature`, and hand Eval the pairs. A signature without a binding has no relation: Eval reads it as UNKNOWN `binding missing`. The Model does no mapping and no comparison.
Step 3 (Eval) reads the pairs. Until step 2 lands, the Eval tests use a stub list of pairs.
