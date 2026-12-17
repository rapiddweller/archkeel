# AD-4403: Index a named method of an object that no variable holds

Status: Proposed. The owner has not decided this record. It replaces the
counter-example "an object literal that no variable holds gets no row" of
[AD-4410](ad-4410-keep-the-cause-of-each-unresolved-typescript-call.md) for methods with a plain name.

## Problem

AD-4410 gives the methods of an object literal an owner when a variable holds the object. An object in an
argument, a return value, a default export or another object has no variable. The code index drops the calls in
its methods without a trace. Its getters, setters and arrow functions already have a row with their location.

## Decision

In the code index, a method with a plain name in such an object gets the location identity of an inline
function, for example `get [3:7]`. Its calls get this caller.

- The method keeps the enclosing function as parent (AD-3920). It is never a declaration of the module.
- A method that has an owner row (a variable or a class) keeps its name.
- The method is a caller, never a target. The compiler can give two such objects one type and then name only
  one of their methods. A call of the method stays `target_not_indexed`.
- A computed or quoted name gets no row. Its calls stay without a caller.
- A method in a scope without a row gets no row.

A verification run does not change, because the location rows exist only in the code index. No rule reads them.

## Not measured

The number of calls that get a caller in a real project is not measured. AD-4410 counts 64 sites in ArchKeel
Studio without a caller row. That number also holds calls at module level.
