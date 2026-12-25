# AD-4403: Index a method of an object that no variable holds as a caller

Status: Accepted. Approved by the owner, 25 December 2026. It amends
[AD-4410](ad-4410-keep-the-cause-of-each-unresolved-typescript-call.md) (its counter-example "an object literal
that no variable holds gets no row") and
[AD-3920](ad-3920-preserve-lexical-owners-for-nested-typescript-declarations.md) (its example of a `Local` scope).

## Problem

AD-4410 gives the methods of an object literal an owner when a variable holds the object. An object in an
argument, a return value, a default export or another object has no variable. The code index drops the calls in
its methods without a trace. Its getters, setters and arrow functions already have a row with their location.

The consumers are the caller search and the change impact of the MCP server.

## Decision

In the code index, a method of such an object gets the location identity of an inline function, for example
`get [3:7]`. Its calls get this caller.

- The method keeps the enclosing function as parent (AD-3920). At module level the row has no parent.
- A method that has an owner row (a variable or a class) keeps its name.
- A computed or quoted name keeps its written form, for example `[key] [3:7]`. The form states no value of `key`.
- The method is a caller, never a target. The compiler can give two such objects one type and then name only
  one of their methods. A call of the method stays `target_not_indexed`.
- A named function in the method gets a row with the method as parent. It can be a target.
- A method in a scope without a row, such as a class static block, gets no row.

A verification run does not change, because the location rows exist only in the code index. No rule reads them.

## Limits

These limits apply to `<callback>` rows today, and now also to these methods.

- The name is not stable. A line above the method changes the location. A comparison of two snapshots then shows
  "removed" and "added".
- A method that moves to the location of a deleted method of the same name can show a false "changed".

`{...} as const` and `{...} satisfies T` count as an object that no variable holds. The method gets a location,
not the name below the variable. To unwrap the initializer gives these methods member rows in a verification run
also. That changes evidence that rules read, so it needs its own decision.
