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
