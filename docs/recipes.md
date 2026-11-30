# Language recipes

A port is the published path a caller uses. A composition root is the place that
assembles dependencies for one launch. These are design choices, not a built-in
one-root rule. A door is a written relation; a window is an unbounded runtime effect.
An interface alone does not prove the implementation that runs. The
[rule catalog](rules.md) states which forms each language can decide.

## Python

- Use a module or function for fixed behavior, a concrete value type for data,
  or a small consumer `Protocol` for a required capability.
- Assemble dependencies at one root per launch. A CLI and a server can have separate roots.
- A plain import and direct named call are written doors when binding is proven.
  An injected receiver or plugin-selected handler stays open when its target is unproved.
- Computed imports, reflection, mutable registries and monkeypatches can leave windows.
  A fixed-name runtime loader is a FAIL under `FIXED-RUNTIME-LOAD`, not a plain import.
- Java habit to avoid: an interface and implementation class for every service.

## TypeScript

- Use an ES module or function as a port, a concrete type or union for data,
  or a small consumer interface for an object capability.
- Assemble dependencies at one root per browser, server or worker launch.
- A named import and a closed `switch` with written calls give structural doors.
  A handler selected from an open registry remains a window when the target is unproved.
- Provider overrides, prototype changes and computed imports can leave windows.
  An interface or type-only import does not prove a runtime receiver.
- Java habit to avoid: an `IService` for every class.

## Dart

- Use a library or function as a port, a concrete type or enum for data,
  or a small consumer `abstract interface class` for a capability.
- Assemble dependencies at one root per launch. Route-local construction can use that wiring.
- A written import gives a dependency door. A closed enum switch names its alternatives.
  An unproved provider lookup or virtual receiver leaves the target open.
- `dynamic`, `noSuchMethod`, service locators and platform handlers can leave windows.
  The current collector does not report every such runtime effect.
- Java habit to avoid: one interface and one file for every class.

## Rust

- Use a module or function as a port, a concrete struct or enum for data,
  or a small consumer trait for a required capability.
- Assemble dependencies at one root per executable or supported launch.
- A proven direct call or an enum match with written calls gives structural doors.
  A `dyn Trait` call with an unproved target stays open.
- Trait objects, callbacks, destructors and generated code can leave windows.
  A trait bound or derive alone does not prove runtime dispatch or its absence.
- Java habit to avoid: a trait and implementation for every concrete type.
