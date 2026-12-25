# AD-2260: Doors and windows: the one model

Status: accepted. Decided by the owner, 2026-12-01.
The claim in [AD-4107](ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states) limits rule 1
(an implicit call without a written name is no door) and rule 3 (only recognized runtime forms are windows).

**ArchKeel never claims more than it can prove.** An honest UNKNOWN is worth more than an unproven PASS.

This is the single source for every agent. Anything that goes against it is corrected at once.

1. **Door.** A dependency that the code writes and that the resolver binds: an import, a path, a type
   name, a method call or an operator on a value (decided by the resolved owner, AD-2190).
   ArchKeel decides every door: PASS or FAIL. A door is never UNKNOWN.
2. **Code that runs because a value of a type exists** (drop, derived traits, generic instantiation,
   formatting) belongs to the door of that type. It is not a window.
3. **Window.** A run-time choice that the written code cannot bind: a call through `dyn Trait`, a call
   through a function pointer, a dynamic import, reflection, a process launch, a load driven by the
   environment. Each window is approved in the contract, or it is a FAIL. A FAIL is fixed by an
   approval or by rebuilding the code as a door.
4. **The contract is the one truth.** `requires A -> B` grants B's public list. The provider's public
   list is the door (AD-2220). A type that other components really use goes into that list (one line).
   Build a narrow view only when the type exposes real internals.
5. **One resolver per language.** Rust: the compiler (`tools/rustc-facts`). Python, TypeScript, Dart:
   the static resolution rules of the language, implemented once in its collector. No second mechanism
   answers the same question.
6. **No cameras.** ArchKeel does not guess run-time behaviour from data flow, held types, value flow or
   patterns. If the written code and the resolver cannot decide, it is a window.
7. **Fix the instrument, not the code.** Never change user code to please the analyzer. A count that
   looks wrong is first a bug in ArchKeel.
8. **Hours, not weeks.** A task that needs more than a few hours means the approach is wrong. Stop and
   simplify the design.

9. **Four results, one meaning each.** PASS: conformity proven within the checked scope. CONDITIONAL PASS:
   conformity holds under explicitly approved premises (approved windows); it is never shown as a plain PASS.
   FAIL: a violation is proven. UNKNOWN: the evidence is not enough for a verdict; it is a defect of ArchKeel
   or missing coverage, and must be 0 at release. Aggregation is fixed: FAIL > UNKNOWN > CONDITIONAL PASS > PASS.
   One FAIL makes the project FAIL; any UNKNOWN forbids an unconditional PASS.
10. **Measure, do not prove.** ArchKeel decides from facts that the resolver gives at once. It builds no proof
   machinery: no data flow, no value flow, no reach closure, no pattern search to show that unclear code is a
   door. If a decision needs a long or complex analysis, the code is not measurable: it is a window or a
   measurement gap. The report tells the agent so, at the site: code that is hard to measure, brittle code
   (computed names, casts, string-driven control flow) and architecture errors (a FAIL door), each with the
   smallest fix (make it a door). A contract approves an exception only with a good reason.

11. **The target has priority.** This model and the plan come before every other rule, test or gate. If a rule,
   test, gate or tool contradicts the model, do not build a workaround to satisfy it: change or remove the rule,
   test or gate. Record the contradiction and tell the owner. Never bend checked code, never weaken a check, and
   never hide a result to make a gate green.

12. **Coverage is evidence.** Not found does not mean absent. Each collector reports the scope it really examined
   (files, build configurations, rule domains). A gap in coverage gives UNKNOWN only for the rules whose domain it
   touches; it never gives PASS, and it never holds unrelated rules.
13. **One authority for verdicts, one for applicability.** Only `eval` produces architecture verdicts. Only contract
   validation decides whether a contract can be checked at all. Parsers, resolvers and the model make technical
   classifications (bound, dynamic, unrecognized, owner), not verdicts. How many functions `eval` uses inside is free.
14. **Contract validation versus evidence validation.** If the collector (its capability profile: language, version,
   configuration) cannot check a rule in principle, the contract load refuses the rule. If it can, but the evidence of
   this project is not enough, the rule is UNKNOWN. The contract parser refuses retired kind words and gives
   migration hints before it builds a typed rule. The rule catalog lists the remaining contract forms.
15. **The compiler is an instrument, not the authority.** ArchKeel records what each fact kind guarantees and what it
   does not: a statically bound reference does not prove run-time behaviour; code in an unbuilt `cfg` branch or
   feature is not covered.

## Superseded once the rebuild lands

- Holder-reach windows for orphan implementations: [AD-516](ad-516-a-trait-impl-in-a-third-module-gives-a-pair-gap-in-rust.md).
- Value flow for receiver reach: #1571 and [AD-804](ad-804-a-written-receiver-type-narrows-a-rust-method-call.md).
- Dependencies from possible trait execution along a path: [AD-806](ad-806-a-trait-impl-runs-in-each-module-that-reaches-its-module.md).
- Drop does not add a dependency from a reader to the module that stored a value.
  The storage tests keep the named type and cycle controls.
- Formatting and generic bounds do not add dependencies on the implementation that a factory hides.
  A call through an erased trait object still has a window at the call.
- A selected blanket method is a door to its provider. The calls inside it do not add doors to its caller.
- Release condition A: [AD-2030](ad-2030-the-final-release-keeps-the-window-inventory-and-rejects-new-windows.md).
- The base review of release condition A.

## Amendment (2026-12-07): derived code and own state

**Derived code (rule 2).** The text "derived code belongs to the door of the type" says where the
site is reported, not that it disappears. The driver skips the bodies of a derive for call sites:
the call that a derive writes is no author's call. It does not skip an erased field handover. A
derive that hands a field of the type `Box<dyn Trait>` (a reference, a box or a count over a trait
object) to a trait method runs whatever the value holds, as a manual impl does (AD-2616). It reports
a `callback_handover` window at the type door: the site is the derive in the file of the type. A
derive over concrete fields reports none: the coercion to `&dyn Trait` alone erases nothing. A derive
never calls through a fn pointer or a closure field, so only trait objects count.

**Own state in Python (rules 6 and 10).** An attribute write on the receiver of a method, `self.a = v`
(also `self.a: T = v` and `self.a += v`), is a write to the own state of its class and not a window
when the write can run no code of another module. The method is defined directly in the class body,
has no decorator, and never rebinds the receiver. The class has no keyword (no metaclass), no
decorator, and no `__setattr__` or `__delattr__`. Each base is absent, `object`, a builtin name that
nothing shadows, or a bounded class of the same module that is defined once. Every other write stays a
window: a write on another parameter, a module or an imported object, an alias, a deeper attribute
(`self.a.b`), a closure, `setattr`, `delattr`, `__dict__` and `vars`, a user `__setattr__`, a base from
another module (also a scanned one), a metaclass, a decorated class or method, a function that is no
method. The probes are in `tests/test_cli_v6_python_own_state_writes.py`. A base from another scanned
module is not followed: no fixture needs it.

**A written path (rule 1).** A written path is a door of the item that its last segment binds, also
through aliases and re-exports. A path whose last segment binds an item inside a type (a variant, an
associated function or constant) is a door of that type, also when its base is a type alias, a
re-export or a `use` rename. The bare name of an alias in a type position stays a door of the alias
item, and a function that returns the type is a door of the function. The driver writes the entry of
the type next to the path, so that a forbidden type cannot be reached through an alias that the
provider publishes. The probes are in `tests/test_cli_native_rust_written_path_last_segment.py`.

**Own state needs a proof (replaces the own-state paragraph above, owner decisions 2026-12-08).** A
method is a plain function: `Local.patch(Store)` runs it with the class `Store` as `self`, and
`self.page = v` then changes `Store`. A write on the receiver is own state only when the scan proves,
inside the scanned scope (the part roots), that nothing can call a method of the class without an
instance. The proof is a name-based presence check: no flow, no alias, no subclass analysis. The class
is not proven when its own module reads its name other than as the callee of `C(...)` or in an
annotation (a base of another class is such a read), or lists it in `__all__`; when its name occurs as
an identifier, an attribute or an imported name in any other module; when a star import takes its
module; or when its module, or a module that imports its module, reads `getattr`, `vars`, `setattr`,
`delattr`, `type(x)`, `__class__` or `__dict__`. A class of a function body is never proven. The class
has no decorator, no keyword, no user `__setattr__` or `__delattr__`, and no base but `object` or a
builtin that nothing shadows. Missing observation is no proof: the write stays a window. The window
text does not yet name the cause (`own-state not proven: <cause>`): no gap field exists for it, and the
Studio tests assert the current text. The probes are in
`tests/test_cli_v6_python_own_state_{writes,exposure,super,adversarial}.py`. Verdicts that moved
(PASS to a window): `same-module-base`, `base-chain`, `a subclass that nothing reaches`, and a class
that another module names.

**An approval names one operation (owner decision 2026-12-08).** The anchor of a Python writer window
binds the qualified name of its item, the digest of the whole item (the module for a write at the
module level) and the normalised statement, without a position or an ordinal. A change in the item
ends the approval, a restored byte-identical item holds it again, and an edit in another item or file
does not touch it. Two writes of one item that read the same are ambiguous: no approval applies to
either (`ambiguous_operation`). The TypeScript, Dart and Rust anchors bind the item name and the
statement but not the item digest: see the PR text.

**A single name has its route in its `use` (rule 1).** The left operand of an overloaded operator, when it is a
unit struct value, is the receiver of the selected method. Its facade is the module of its written path; for a
single name (`Alias == Alias`, `Y == Y`) it is the module of the `use` that binds the name. The port that
covers the type decides: PASS with it, FAIL without it. The probes are in
`tests/test_cli_native_rust_written_path_last_segment.py`.
