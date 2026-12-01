# AD-2260: Doors and windows: the one model

Status: accepted. Decided by the owner, 2026-12-01.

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

9. **Three results, one meaning each.** A door is PASS or FAIL. A window is PASS under its premise
   (approved in the contract) or FAIL (not approved). UNKNOWN means only that ArchKeel could not measure:
   a missing compiler fact, a parser failure, a configuration that was not built. An UNKNOWN is a defect of
   ArchKeel, not of the checked code, and must be 0 at release. The report shows a PASS under a premise
   apart from a proven PASS.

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

## Superseded once the rebuild lands

- Holder-reach windows for orphan implementations: [AD-516](ad-516-a-trait-impl-in-a-third-module-gives-a-pair-gap-in-rust.md).
- Value flow for receiver reach: #1571 and [AD-804](ad-804-a-written-receiver-type-narrows-a-rust-method-call.md).
- Release condition A: [AD-2030](ad-2030-the-final-release-keeps-the-window-inventory-and-rejects-new-windows.md).
- The base review of release condition A.
