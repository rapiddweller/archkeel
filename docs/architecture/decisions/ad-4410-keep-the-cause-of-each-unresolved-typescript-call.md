# AD-4410: Keep the cause of each unresolved TypeScript call and attribute more calls

Amended by [AD-4403](ad-4403-index-named-object-methods-as-callers.md): in the code index, a method of an object
literal that no variable holds has a caller row.

## Decision

Keep the embedded tsrs compiler (AD-3632). Fix evidence loss in its collector first.
The collector is the one owner of this evidence. Model, Eval and Report are unchanged.

1. `Unresolved` in `declarations/model.rs` names the compiler outcome that leaves a call without a
   unique target: no symbol, type-only binding, untyped callee, no signature, signature not in the
   symbol, constructor mismatch, target not indexed, ambiguous target. `calls.rs` returns it.
   Admission writes its text into `CallData.reason`. The old single text is deleted.
2. An object literal that initializes a variable with a published row owns the methods that it
   declares. Their calls now have a caller. Before, 66 calls of Immer were dropped without a trace.
3. A `let` function is a target when the file is a module and never writes the binding. The compiler
   reports a write through `is_write_access`, including `++` and destructuring. A binding that a
   script file declares stays refused, because another file can write it.

## Measurement

Oracle: the TypeScript 5.9.3 checker. A site counts when its resolved signature is declared in a
first-party source file. Recall is the share of those sites that have a target.

| Input | Sites | Before | After |
| --- | ---: | ---: | ---: |
| Immer `f7ed8c8f61d4` | 370 | 231 (62.4 %) | 350 (94.6 %) |
| ArchKeel Studio | 1,910 | 1,519 (79.5 %) | 1,519 (79.5 %) |

Studio has no object-literal methods under a variable and no `let` function. It does not change.

## Remaining loss, by owner

- Collector, not emitted: calls in object literals that no variable holds, and calls at module
  level. Both have no caller row. Studio: 64 sites.
- Collector, emitted without a target: interface members, optional chains and unions
  (`untyped_callee`, `signature_not_in_symbol`). The compiler resolves them to several or abstract
  declarations. The collector keeps its rule: one unique indexed declaration. Each case keeps its cause.
- Admission, Model and the queries are not a cause in these samples.

## Counter-examples

- A `let` function that the file writes (`moved = ...`) has no target. A test pins it.
- A `let` function in a script file has no target.
- A call with an `any` callee stays unresolved with its cause. No cause ever creates a target.
- An object literal that no variable holds gets no row. Its calls stay without a caller.

## Not done yet

- Declaration limitations are still reduced to counts in the scan premise. A separate change keeps them.
