# AD-2550: Rust external doors use the written crate

The external scope rules use the crate at the head of the written path.
Rustc binds that name, including a Cargo alias, to a crate identity.
`sha2::Digest` is a door to `sha2`. The definition in `digest` does not add a door.

An import through a facade is a door to the facade. Later use of the imported name
does not add an external door to the defining crate. A selected method, field, or
derive definition alone does not establish a written crate.

For a qualified macro, expansion data names the definition. The collector uses
Rustc's extern lookup to prove the written crate when it can. An unproved
qualified external route keeps its coverage gap. An unqualified macro uses its
import or `extern crate` declaration.
The compiler receipt closes the lexical invocation gap only at the same module,
source location and macro path. The collector keeps other gaps.

The compiled fixture checks an undeclared facade, a facade outside its allowed
scope, and an allowed facade with an undeclared defining crate.

## Limit in rustc 1.97.0

The native self-check has 138 qualified macro sites without a binding for the
written crate. Expansion data retains the invocation spelling and the macro
definition. Two facades can re-export the same definition, and a local import
can shadow the same written name. The definition path gives no evidence about
which facade the caller used.

Rustc clears the segment IDs before it checks the
[final macro resolution](https://github.com/rust-lang/rust/blob/2d8144b7880597b6e6d3dfd63a9a9efae3f533d3/compiler/rustc_resolve/src/macros.rs#L921-L937).
The resolver does not export those bindings, even to `after_expansion`.
HIR contains the expansion and has no path for the original invocation.
The crate store records the extern name and retains one diagnostic site per crate.
Keep UNKNOWN where that record does not prove the written crate.
