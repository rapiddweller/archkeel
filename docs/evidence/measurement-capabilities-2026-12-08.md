# Measurement capabilities by language (2026-12-08)

Rule of this note: ArchKeel states what it measured. It never states symbol-level or signature-level enforcement where only import-level measurement exists.

Cell values:

- **MEASURED**: the collector records the evidence and a rule reads it. A test name is given.
- **PARTIAL**: part of it is measured. The text says what is missing.
- **NOT MEASURED**: no evidence is recorded or no rule reads it. The verdict is then UNKNOWN or a held rule. The text names the limit.

Order of work (owner clarification): the Python column first. The TypeScript, Rust and Dart columns follow (section 4, not written yet).

Tests that I ran for this note (all pass at the head of this change): `tests/test_cli_v6_python_door_granularity.py` (14 tests, real Core, written for this note), `tests/test_cli_contract_public_users.py`, `tests/test_cli_native_python_reexport.py`, `tests/test_cli_native_unused_public.py` (174 tests together).

## 1. Python column

| Row | Value | Evidence and limit |
|---|---|---|
| (a) Component ownership by directory claims | MEASURED | A `.archkeel.json` in a directory claims it (`add_component`). Every plant of `test_cli_v6_python_door_granularity.py` resolves `app.lib.*` to `lib` and `app.cli.*` to `cli` this way. Not planted: overlapping claims and a module that no node claims (`docs/rules.md:21` says `interface_boundary` and `complete_requires` need unique ownership). |
| (b) Technically public symbols | PARTIAL | Visibility of Python is a naming convention: a name with a leading underscore is private, a dunder name is public (`native/python/src/declare/parameters.rs`, `visibility`, basis `convention`). The collector states module constants, plain module bindings and re-exports (`from m import X as X`, names of a literal `__all__`), AD-2404. A non-literal `__all__` is withheld (`unread_all`). Tests: `test_cli_native_python_reexport.py`, `test_cli_contract_public_users.py`. Missing: no plant for a class member or an instance attribute: they are not module-level items. "Technically public" is not "intended public": the intended interface is the contract list (AD-2404). |
| (c) Observed production dependencies | PARTIAL | Import level: MEASURED. A from-import records the module and each imported name. An import of a module object records the module. A read of an attribute through a module binding records `module:name` (plant `module object, then an attribute call`: rows `app.lib.impl` and `app.lib.impl:decide2`). Call level: the profile states `live_call_facts` for Python (`profile_traits.rs:97`), but `complete_requires` does not judge a call: after a granted import, a renamed call is no new finding (plant `a published name renamed after a granted import`: PASS). A module object handed to another function is not followed: REQUIRES is UNKNOWN and `WINDOWS-ACCEPTED` fails (plant `test_a_module_object_handed_on_holds_the_rule_unknown`). I did not find or run a rule that reads Python call facts for a requires decision. |
| (d) Intended public interfaces that the contract can bind | MEASURED | A `provides` operation binds `module:symbol` (`app.lib.impl:decide`). A grant `through: ["api.decide"]` names the operation. A `public` entry can name a module or `module:name`. Tests: all plants of the slice (`from-import of the published name`: PASS). The binding is a path and a name. It is not a signature. |
| (e) Unauthorized cross-component access | MEASURED at import granularity only | See section 2: the door is the written import, not a call and not a symbol use. Rule: `complete_requires`. `interface_boundary` is not planted in this slice. |
| (f) Operation signatures and types | see section 3 | DECLARED yes. MEASURED yes (text). ENFORCED no. |
| (g) Missing evidence and unsupported capabilities | MEASURED for the causes below | Observed in real-Core plants: `WINDOWS-ACCEPTED` FAIL for a computed `importlib.import_module(name)`; `REQUIRES` UNKNOWN with "incomplete scope: the rule left 1 imports undecided" for `getattr(module, name)` and for a module object handed on; `contract_hygiene_not_ported` with the subject `hygiene:S8 signature conformity:.archkeel.json` for a declared signature. Listed from the code, not planted by me: `python_incomplete`, `parse_work_limit`, `missing_source`, `interface.usage_unknown`, `unused_public_undecided`, `unused_public_missing_item`, and the route causes `unread_all`, `ambiguous_reexport`, `uncertain_hop`, `escaped_write`, `escaped_namespace`, `escaped_child_module`, `escaped_value`, `escaped_name` (`native/facts/src/reason.rs`, `native/facts/src/vocab.rs`). |

### 2. What "access to the internals fails" rests on (Python slice)

The slice is `fixtures/e2e-v6-python`: component `lib` publishes `api.decide` bound to `app.lib.impl:decide`. Component `cli` is granted `through: ["api.decide"]`. The rule is `complete_requires`.

**The door is the import as the collector records it.** The rule compares each recorded import of `cli` that reaches `lib` with the ports of the grant. A port is a `module:name` that the provider publishes.

Real-Core results (`tests/test_cli_v6_python_door_granularity.py`):

| Plant in `cli` | REQUIRES | Rows that fail |
|---|---|---|
| `from app.lib.impl import decide` (valid control) | PASS | none |
| `from app.lib.impl import decide` then `d = decide; d(a)` | PASS | none: a call is not judged |
| `from app.lib.internal import secret` | FAIL | `app.lib.internal:secret`, "missing dependency port" |
| `from app.lib.impl import decide2` (same module, unpublished name) | FAIL | `app.lib.impl:decide2` |
| `import app.lib.impl as m; m.decide(a)` (published name) | FAIL | `app.lib.impl`: a module object needs the whole module as a port (a sound false FAIL) |
| `import app.lib.impl as m; m.decide2(a)` | FAIL | `app.lib.impl` and `app.lib.impl:decide2` |
| `from app.lib import impl; impl.decide2(a)` | FAIL | the same two rows |
| `import app.lib.internal as i; i.secret()` | FAIL | module row and name row |
| `importlib.import_module('app.lib.internal')` (literal) | FAIL | `app.lib.internal` |
| `importlib.import_module(name)` (computed) | REQUIRES PASS, run FAIL | `WINDOWS-ACCEPTED` FAIL: a window is never a PASS of the run |
| `getattr(m, name)(1)` on a module object | REQUIRES UNKNOWN, run FAIL | "incomplete scope: the rule left 1 imports undecided" |
| module object handed to another function | REQUIRES UNKNOWN, run FAIL | window |

So the failure rests on: (1) the written import statement or the written attribute read of a module binding; (2) the grant of `cli` and the `provides` binding of `lib`; (3) a literal `importlib` load, which counts as an import. It does not rest on a call, on a type, or on a name that the code never writes in a way the collector reads. What the collector cannot bound becomes a window or UNKNOWN: the run does not read PASS.

Not tested: a name that starts with an underscore (the rule has no Python privacy; the contract list is the only interface), and `interface_boundary` for Python.

A text in the code does not match the plant: `profile_traits.rs:197-203` says a use through a Python module object is no record ("their import stays the one place to judge"). The plant shows a name row (`app.lib.impl:decide2`) for `m.decide2(...)`. The code comment is outdated or the row comes from another producer. Not fixed here. It needs the owner of the Python collector.

### 3. Operation signatures in Python

Three different things. They must not be mixed.

| Level | What | State |
|---|---|---|
| DECLARED | The contract field `provides[].operations[].signature`: `parameters` (`name`, `type`, `omittable`) and `returns`; also `errors`, `async` (`native/contract/src/node6.rs`, `Operation`, `Signature`). | The Writer accepts it. |
| MEASURED | The Python collector records, for each function, its parameters in order (`name` with the `*` or `**` prefix, `annotation` as written text, `kind`: `positional_only`, `positional`, `varargs`, `keyword_only`, `kwargs`, `default` as written text, `default_known`), `receiver_parameter`, the `returns` annotation as written text, and `async` (`native/python/src/declare/parameters.rs`, `signature`). The model reads them as a `Signature` and the flag `signature_complete` (`native/model/src/symbols.rs`). | Text as written. No resolved types. No `errors`. |
| ENFORCED | NOT for `provides`. The bridge drops `Operation.signature`, `Operation.async` and `Operation.errors` with the hold "S8 signature conformity" (`native/contract/src/node6_bridge.rs:40, 82-84`). | Plant `test_a_declared_signature_is_held_unknown_and_never_compared`: a signature that matches the measured one and a signature that contradicts it give the same result. Every rule is PASS and the run is UNKNOWN with the gap `contract_hygiene_not_ported`. |

The only enforced signature comparison that I found is for a UML target entity: `native/eval/src/uml_details.rs:31` and `signature()` (causes such as "parameter name or order differs", "return annotation differs"). It reads `declarations.uml`, not `provides`. I read this code. I did not run a UML plant for this note.

## 4. TypeScript, Rust, Dart

Not written yet (lower priority by the owner clarification). What the code already states, as pointers only and not as cell values:

- `Profile::import_level_only` is true for Dart and TypeScript (`native/facts/src/profile_traits.rs:162`). AD-2390 says: imports, targets and gaps; no symbols, calls, references, bindings or constructs.
- `Capability::contract_limits` refuses symbol-level `through` ports, symbol-level `public` entries and symbol-level UML targets for Dart and TypeScript at contract load (`native/core/src/capability.rs`). Test: `tests/test_cli_native_dart_interface.py::test_a_symbol_level_publication_is_refused_by_name`.
- Rust needs the compiler inventory for the requires and interface rules (`RuleSupport::CompilerFactsRequired`). `symbol_facts` is false for Rust (`profile_traits.rs:146`).
- Comment and code disagree in `profile_traits.rs`: `symbol_facts()` returns true for TypeScript and Dart, while the doc comment of `import_level_only` says that their collectors state no symbol facts.

## 5. Wording check (overstated claims)

Not done yet for the whole repository. Done for the files above: no overstated claim found in the Python-slice code paths. The search of docs, schema, Studio and CLI text follows with the other columns.
