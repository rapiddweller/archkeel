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
| (b) Technically public symbols | PARTIAL | Visibility of Python is a naming convention: a name with a leading underscore is private, a dunder name is public (`src/native/python/src/declare/mod.rs`, `visibility`, basis `convention`). The collector states module constants, plain module bindings and re-exports (`from m import X as X`, names of a literal `__all__`), AD-2404. A non-literal `__all__` is withheld (`unread_all`). Tests: `test_cli_native_python_reexport.py`, `test_cli_contract_public_users.py`. Missing: no plant for a class member or an instance attribute: they are not module-level items. "Technically public" is not "intended public": the intended interface is the contract list (AD-2404). |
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
| MEASURED | The Python collector records, for each function, its parameters in order (`name` with the `*` or `**` prefix, `annotation` as written text, `kind`: `positional_only`, `positional`, `varargs`, `keyword_only`, `kwargs`, `default` as written text, `default_known`), `receiver_parameter`, the `returns` annotation as written text, and `async` (`src/native/python/src/survey/declared/parameters.rs`, `callable`). An unread default sets `default_known` to false. The model withholds the signature when `signature_complete` is false (`src/native/model/src/symbols.rs`, AD-3630). | Text as written. No resolved types. No `errors`. |
| ENFORCED | NOT for `provides`. The bridge drops `Operation.signature`, `Operation.async` and `Operation.errors` with the hold "S8 signature conformity" (`native/contract/src/node6_bridge.rs:40, 82-84`). | Plant `test_a_declared_signature_is_held_unknown_and_never_compared`: a signature that matches the measured one and a signature that contradicts it give the same result. Every rule is PASS and the run is UNKNOWN with the gap `contract_hygiene_not_ported`. |

The only enforced signature comparison that I found is for a UML target entity: `native/eval/src/uml_details.rs:31` and `signature()` (causes such as "parameter name or order differs", "return annotation differs"). It reads `declarations.uml`, not `provides`. I read this code. I did not run a UML plant for this note.

## 4. TypeScript, Rust, Dart

Read from the code and from the tests named. Only the plants marked "plant" were run by me for this note; for each other cell I name the test that I ran or say "read, not run". Rows (d) and (e) for these languages are shown together with (a) to (c) to keep the table short.

### 4.1 TypeScript (import level only, AD-2390)

| Row | Value | Evidence and limit |
|---|---|---|
| (a) Ownership by directory claims | MEASURED | Module names come from the path (plant: `app.src.lib_x2e_ts`); a `.archkeel.json` claims the directory. Same mechanism as Python. |
| (b) Technically public symbols | NOT MEASURED for the rules | The reply holds only the sections `imports` and `unknowns` (plant: one record set `imports`; `native/typescript/src/collect.rs:192`). `public_symbols` is false. `unused_public` is refused at load (`RuleSupport::Refused`). The compiler provider of AD-3420 publishes declarations for the Explorer only: no rule reads them. |
| (c) Observed production dependencies | PARTIAL | Import level: MEASURED. A named import carries the written name (plant: `symbol: "a"`, `symbols_known: false`). Calls and references: NOT MEASURED. A computed `import()` or `require()` is a window ("Unproven or shadowed require call", "Computed ... cannot be resolved"). |
| (d) Intended public interfaces | PARTIAL | A module path only. A `public` entry or a `through` port with `module:name` is refused at load: "TypeScript is supported at import level in 5.0 ... symbol-level through port" (test `tests/test_cli_v6_scan.py::test_a_refused_marker_6_run_is_not_a_pass_for_the_exit_code_or_the_frame`, ran: passes; the run is `command_refused`, status null). |
| (e) Unauthorized cross-component access | MEASURED at module granularity | `complete_requires`, `interface_boundary` and `forbidden_dependency` decide on the import. A `forbidden_dependency` with `target_symbol` is refused (`RuleSupport::WithoutTargetSymbol`). I ran no TypeScript requires plant for this note; the evidence is the shared Eval path and the existing TypeScript tests (not run). |
| (f) Signatures and types | NOT MEASURED | No collector record carries a parameter or a type. A declared contract signature is held by the same bridge hold as for Python (code: `node6_bridge.rs`; plant only for Python): the run reads UNKNOWN. |
| (g) Missing evidence | MEASURED (plant) and listed | Plant: `source_resolution_gap` "moduleResolution classic is not observed" holds the run UNKNOWN. Listed from the code: unresolved module, `typescript_runtime` and `typescript_outside_script` windows (AD-2390), `TypeScript` cross-part import gap (`tests/test_cli_system_run.py::test_a_typescript_import_across_the_parts_holds_the_run_by_its_named_gap`, read, not run). |

Flag: `Profile::symbol_facts()` returns true for TypeScript and Dart although their replies hold no symbol records. The comment now says so. A change to false is a behaviour change (the symbol part of a UML target becomes a named gap): for the Compiler or Model owner.

### 4.2 Rust (facts from `rustc` only)

| Row | Value | Evidence and limit |
|---|---|---|
| (a) Ownership by directory claims | MEASURED | Same tree mechanism; crates and modules map to nodes. `tests/test_cli_native_rust_interface.py` (ran, passes). |
| (b) Technically public symbols | PARTIAL | The language visibility (`pub`) is read from the compiler inventory. `symbol_facts` is false in the profile, and `signatures_need_public_types` is true: `unused_public` keeps a type UNKNOWN when a signature may need it (`native/eval/src/published.rs`). |
| (c) Observed production dependencies | MEASURED at the written-site level, with limits | Each written site (a path, a call, an operator) is a record from the compiler: `tests/test_cli_native_rust_target_symbol.py`, `test_cli_native_rust_type_port.py` (ran, pass). Limit KL-2: an operand that reaches a call through a parameter or a field has no written path: UNKNOWN, never PASS. |
| (d) Intended public interfaces | MEASURED | A module, a `module:name` item or a type port. `tests/test_cli_native_rust_type_port.py::test_a_type_port_covers_the_operation_and_only_its_written_entry` (ran, passes). |
| (e) Unauthorized access | MEASURED at the written site (symbol and call form) | `complete_requires`, `interface_boundary` and `target_symbol` rules need compiler facts (`RuleSupport::CompilerFactsRequired`). Without the facts the rules are UNKNOWN. Limit KL-1: an impl in a third module is judged as a caller crossing (sound false FAIL). |
| (f) Signatures and types | PARTIAL | The Rust layer in `native/collect` links parameters and return types to type shapes (`native/collect/src/rust_signature_tests.rs`, read; the filter `rust_signature` matched 0 tests in `archkeel-collect`, so I did not run them). ENFORCED: no. The contract signature is held by the same S8 hold (code, not planted). |
| (g) Missing evidence | MEASURED and listed | `compiler facts required` for the rules above; `callback_handover` and erased-dispatch windows; `type reach not allowed by the operator`. The run needs `ARCHKEEL_ALLOW_BUILD=1` for the type reach (`Makefile`, `self-check-run`). |

### 4.3 Dart (import level only, AD-2390)

| Row | Value | Evidence and limit |
|---|---|---|
| (a) Ownership by directory claims | MEASURED | A module is the namespace plus the path below its scan root (AD-468). `tests/test_cli_native_dart_interface.py` (ran, passes). |
| (b) Technically public symbols | NOT MEASURED | `public_symbols` is false. |
| (c) Observed dependencies | PARTIAL | Import level only (`tests/test_cli_native_dart_imports.py`, not run). |
| (d) Intended public interfaces | PARTIAL | A module path. A `module:Name` entry is refused by name with no frame: `test_a_symbol_level_publication_is_refused_by_name` (ran, passes). |
| (e) Unauthorized access | MEASURED at module granularity | `test_the_dart_interface_rule_reads_the_module_ports` (ran, passes). A rule that needs a symbol fact (`unused_public`, a target symbol) is refused at load: `test_dart_refuses_a_target_symbol_rule_at_load` (ran, passes). |
| (f) Signatures and types | NOT MEASURED | The collector states no signature. |
| (g) Missing evidence | listed | Refusal text "Dart is supported at import level in 5.0; contract items that need Dart symbol facts are refused" (`native/core/src/capability.rs`). Package and grammar gaps: `test_cli_native_dart_packages.py`, `test_cli_native_dart_grammar_gate.py` (not run). |

## 5. Wording sweep (statements that could exceed the measurement)

Searched: `docs/`, `README.md`, `studio/src`, `src/archkeel` (CLI text), `schema/`, `skills/`, and the Rust text of contract, eval, report and core for "symbol-level", "signature", "conformity", "verified", "type-checked", "type-safe".

| File:line | Claim | Verdict |
|---|---|---|
| `studio/src/model/verification-model.ts:148` | "Not enforced for this language: <reason>" | Wrong scope: the hold is a missing check, not a language limit. Changed to "Not enforced: <reason>"; the browser test `tests/test_explorer_authoring_structure_browser.py:208` follows. |
| `native/facts/src/profile_traits.rs:197-203` | "a use through [a Python module object] is no record" | Wrong: Python records a name row. Comment corrected. |
| `native/facts/src/profile_traits.rs:146` | `symbol_facts` true for TypeScript and Dart | Code and reply disagree. Flagged in the comment, behaviour not changed. |
| `studio/src/inspector/design/view-model.ts:189` | "Signature text as declared in the contract; not verified against the code." (planned interfaces only) | Honest. A declared, non-planned interface shows no such note (test `tests/design_inspector_checks.ts:136` expects `null`); the structure view labels "Declared / Measured / Enforced". Not changed. |
| `docs/rules.md:41`, `docs/known-limits.md:114` | "Symbol ports are symbol-level `public` entries"; "decided from the publication route of each named import" | Accurate: they describe the port form and the import-level decision. |
| `native/contract/src/node6_bridge.rs:10-12` | "Dropped for M0 ... signature (S8)" | Honest. |

No claim of a verified signature, a type check or a call-level rule was found in the CLI text, the schema or the skills.

## 6. Open items

- `Profile::symbol_facts()` for TypeScript and Dart (section 4.1).
- Rust signature tests were not run (section 4.2).
- Python: the interface rule `interface_boundary` and a name that starts with an underscore have no plant.
