# AD-2100 Bind specialized inherent Rust calls to the compiler declaration

**Status.** Proposed.

An inherent `impl Record<A>` and an inherent `impl Record<B>` can declare the same method. The method name and the nominal `Record` type cannot distinguish them. Rust selects a declaration for the call during type checking.

Keep the source position of the written call, the position of the selected declaration, and its nominal receiver type. Join the receipt to both syntax sites. Require a production receipt in every verified build and reject a conflicting receipt from any unit. Keep the existing hold when a build does not give a receipt.

This proof records an inherent call as a written edge. It does not interpret rustc's printed `impl#` names or use a runtime reach result as a written route. It does not close an execution effect.

The compiler must select a specialized, inherent impl. The collector needs the written nominal receiver and the matching declaration in a scanned module. Dot calls, macro expansions, and unsupported target placements keep their original result.

The declaration check takes a slice of member locations and nominal types. It does not take a module frame or an iterator that holds one. The caller collects the slice only when the compiler supplies an exact call receipt.

`tests/test_cli_native_rust_compiler_member.py` checks two specializations and a same-named unused function. It also checks missing facts and a verified build that omits the call.
