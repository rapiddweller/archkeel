# AD-3425: A call into another crate is not bound by a name

**Status.** Amended by the owner mandate: the name-based cross-crate fallback of #2504 and #2505 is removed. The title of the
first version ("A manifest dependency names the function of another workspace crate") is superseded.

**What was built and why it is gone.** #2504 resolved a direct call `dep::m::f()` or `use dep::m::f; f()` into the library
of another workspace crate by names: the manifest dependency name, the package name, a directory check. Its soundness
depended on a list of exceptions that grew with each review: a glob import, a macro in item or statement position, a
`macro_rules!` with the name of a silent `std` macro in the crate or in another file (`#[macro_use]`), an attribute or a
derive, a dependency path outside the scan roots. Each review found another way for a local item to bind the dependency
name, and two more stayed open (`#[macro_use] extern crate` of an unscanned crate; a macro in an `include!`d file). A name
cannot prove a target that macros, globs and attributes can rebind. The scan has no compiler to say which one Rust picks.

**Decision.**
1. A call into another crate is bound ONLY when the compiler evidence (rustc facts) proves the target. No code of the scan
   binds it by a name.
2. A call whose path starts with a dependency of the manifest (a workspace package or a registry package, written or reached
   by a `use`) and that no name inside the crate target proves is `unresolved` with the reason
   `cross_crate_target_not_proven`. A call into `std` keeps the plain reason.
3. Resolution inside one crate target is unchanged.
4. No compiler-proven cross-crate call binding exists today. The rustc driver already sees every MIR call: in
   `tools/rustc-facts/src/windows.rs:122-127` a direct call is classified `Call::Direct` and skipped
   (`Call::Direct => continue`). A compiler path would start there: a record with the callee `DefId` and the call span, and a
   Facts version change. It is not built. It is a follow-up that starts when a rule needs a call across crates.
5. The reason text stops in the collector. The Model reads only the `Unresolved` status of a call
   (`native/model/src/symbol_sites.rs:260-275`); `CallData.reason` has no reader in the Model or in Eval. The Inspector
   shows what the published call fact carries.
6. A call that no path starting with a dependency names gets the plain reason: a glob import of a dependency
   (`use dep::*; f()`), a re-export (`pub use dep::f;` then `crate::f()`), and a type alias of a dependency type. They stay
   `unresolved` and the reason does not name the crate (controls in `cross_crate_calls_tests.rs`).

**What is lost.** On the native tree of this repository (47971 calls, scope `native`, tests excluded) the resolved calls go from
3434, of which 136 across crates, to 3298, of which 0 across crates; 713 calls now carry the named reason. The Inspector shows
no callee for a call into another crate. The one rule that reads call sites is the declared UML `calls` relationship
(`native/eval/src/uml_symbols.rs:121-131`): it passes only on a `Resolved` site that names the declared target, and an
unresolved site gives `Assessed::Unknown`, never PASS; a FAIL needs a site that is `NotApplicable`
(`uml_symbols.rs:133-146`), which a call into a dependency is not. The `target_symbol` and `through` rules read imports,
not calls (`native/eval/src/direction.rs:109-124`), so they do not change.

**Check.** `native/rust/src/cross_crate_calls_tests.rs`: a call through a dependency stays unresolved with the named reason; the
counter-examples of the reviews (glob, macro in item position, silent-name macro, `#[macro_use]` from another file,
`#[macro_use] extern crate`, `include!`, an unreadable derive, a path outside the scan roots) stay unresolved by construction,
with no exception list; a call inside one crate target still resolves. Mutation: restoring the name fallback fails two controls.
`measure_calls_of_a_real_tree` (ignored) counts the calls of a real tree.
