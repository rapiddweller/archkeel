# AD-4030 Relate public Rust bindings to declarations

Model reads compiler configurations at the inventory boundary. The
publication index uses the same bindings and site evidence as the other
door queries. Preserve the build name for conflicting declarations.

A contract can name a public `pub use` binding. The declaring module
can have a different name. A local name search alone reported a missing
definition for `native.archkeel_model:AbsentSymbol` (#2800).

Use the existing rustc inventory. The compiler identifies the public
re-export and the declaration site. The Rust producer joins the site
to one declaration by module, file, line and column. The producer keeps
the original item separate from the nominal type. A constructor names
its parent. An alias does not become the aliased type (AD-3524).

Model checks the original identity within each build. Debug and release
can use different crate hashes. Across builds, require the same source
declaration ID. A missing build, conflict or missing declaration cannot
prove the binding. A direct definition cannot override a conflicting
re-export. Keep the compiler cause, builds and available source evidence.
An unbuilt alternative holds declaration checks in its module. Only Eval decides
whether the observed declaration satisfies the contract.

Do not infer a grant from a matching name or add another Rust resolver.
The operator controls compiler execution under AD-3426. The CLI controls
in `test_cli_native_rust_public_binding.py` cover renamed, grouped and
glob exports, shadowing, different build targets and a denied build.
`graph/written_tests.rs` checks incomplete and conflicting evidence.
