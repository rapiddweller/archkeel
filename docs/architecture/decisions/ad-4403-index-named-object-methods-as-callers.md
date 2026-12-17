# AD-4403 Index named TypeScript object methods as callers

The `get` method of `objectTraps` in Immer calls `isDraftable` at
`src/core/proxy.ts:143`. The collector looked for a class owner.
It found none and lost the caller and the call.

In the code index, use the location identity of an inline function for
an object method with an identifier and a body. Two objects can each
define `get`. Neither method declares a module function named `get`.
Keep nested declarations with their lexical owner (AD-3920).
Use the existing TypeScript checker for targets (AD-3627).

Verification keeps the existing scope rules. Computed names stay out of
this change. The compiler test checks two methods with the same name,
two distinct callers and one target.
