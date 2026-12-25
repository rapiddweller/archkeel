# AD-3920: Preserve lexical owners for nested TypeScript declarations

Amended by [AD-4403](ad-4403-index-named-object-methods-as-callers.md): in the code index, an object literal
method has a row, so its scope is `Owned`. In `Verification` mode it stays `Local`.

## Reason

The TypeScript declaration walk gave a parent only to class members. A function inside a
function had no parent. The index named it `module.ping`. A `signature_conformity` binding
`module:ping` then matched a function that is not at module level. A real module-level `ping`
became ambiguous (#2655).

## Decision

Track the lexical scope of each node during the walk. A scope is one of three values:

- `Module`: no enclosing function. The declaration has no parent.
- `Owned(row)`: the nearest enclosing function-like declaration has a published row.
  The declaration gets that row as parent. Its name is `module.outer.ping`.
- `Local`: an enclosing function-like node or class static block has no row.
  Examples: an object literal method, a class static block, a getter in `Verification` mode,
  an anonymous default export function. The collector publishes no row for a non-member
  declaration in this scope.

Class members keep the class as parent. A top-level declaration is unchanged.

## Alternatives and limits

A coverage gap for each skipped declaration adds a signal that no rule reads. A skipped row
can only give `UNKNOWN`, never `PASS`. A declaration in a `namespace` or a bare block still
has no owner, because the walk publishes no namespace row. Track this as a separate issue.

## Checks

`typescript/src/compiler/current.rs` tests nested functions in `CodeIndex` and `Verification`
mode. They cover a function, a method, an arrow function and the four unpublished scopes above.
Each test keeps a real module-level `ping` as the only parentless `ping`.
`signature_nested_ts_eval_tests.rs` checks that `signature_conformity` gives no PASS for
a nested function and no ambiguity for a module function.
