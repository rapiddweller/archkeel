# AD-2100 Bind specialized inherent Rust calls to the compiler declaration

**Status.** Proposed.

An inherent `impl Record<A>` and an inherent `impl Record<B>` can declare the same method. The method name and the nominal `Record` type cannot distinguish them. Rust selects a declaration for the call during type checking.

Keep the source position of the written call, the position of the selected declaration, and its nominal receiver type. Join the receipt to both syntax sites. Require a production receipt in every verified build and reject a conflicting receipt from any unit. Keep the existing hold when a build does not give a receipt.

This proof records an inherent call as a written edge. It does not interpret rustc's printed `impl#` names or use a runtime reach result as a written route. It does not close an execution effect.

The edge reaches the impl module even if that module does not bind the receiver name. A named edge needs a type route to the exact receiver. If the route is unproven, the edge states no symbol and no publication hop.

The compiler must select a specialized, inherent impl. The collector needs the written nominal receiver and the matching declaration in a scanned module. Dot calls, macro expansions, and unsupported target placements keep their original result.

`tests/test_cli_native_rust_compiler_member.py` checks two specializations and an unused function with the member's name. It also tests receiver-name collisions with a function, nominal type, alias, and macro. Missing facts and a verified build that omits the call keep the hold.
