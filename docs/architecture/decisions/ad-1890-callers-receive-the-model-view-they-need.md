# AD-1890: Callers receive the model view they need

**Status.** Accepted by the architect (M7.3, #2335).

**Decision.** The owner of a model value answers narrow queries or returns the fields a caller needs.
Keep internal storage with its owner. Keep the same verdicts and violation details.
Measure the window changes after each change.

- `Symbols` checks its private member inventory. UML selects the scope and reports the existing result.
- MODEL publishes `UnassignedModule` so EVAL can write the same violations from held rows without the model or graph.
- `Window` keeps the pattern site private and exposes the approved pattern ID so REPORT can count accepted windows.
- MODEL gives REPORT pattern IDs and member counts so REPORT can write the inventory without contract declarations.
