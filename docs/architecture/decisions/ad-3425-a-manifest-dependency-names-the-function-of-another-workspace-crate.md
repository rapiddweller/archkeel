# AD-3425: A manifest dependency names the function of another workspace crate

**Status.** Proposed by the Data owner. It extends AD-622 (each target is a crate) for direct calls only.

**Problem.** The Rust call reader resolved a call only inside one crate target. A call such as
`archkeel_model::door_reach::decide(..)` from another crate of the workspace stayed `unresolved`, so the Explorer
showed no callee for most calls between crates.

**Decision.**
1. A direct call resolves into another crate only when ALL of these hold:
   - the first name of the written path (or of the `use` that binds it) is a dependency in the manifest of the calling
     crate, and no local name or conditional binding hides it (`classify`, the rule of the import edges);
   - the dependency is a workspace package, not a registry or git package, and not a crate of the sysroot;
   - exactly one workspace crate has that package name, and it has a library target (`Workspace::unique_library`);
   - the rest of the path names an unconditional function with a unique binding at its definition site in that library.
2. A function that the library only re-exports (`pub use`) is not found at the written path: the call stays
   `unresolved`. No re-export graph is read in this step.
3. An ambiguous crate name stays `unresolved`. The old "first crate of a name wins" rule is not used for calls.
4. The written-call proof (`written_target`) stays for calls inside the calling crate. A cross-crate call states
   `targets` and `target_evidence_ids` only.
5. No Facts field changes: Facts 15 and archive 16.

**Check.** `native/rust/src/cross_crate_calls_tests.rs`: a call through a manifest dependency resolves (direct path and
`use` alias); a missing function, a re-export and a registry crate stay `unresolved`; two crates of one name stay
`unresolved`; a binary crate is no target. Mutation: dropping the uniqueness test makes the ambiguous-name test fail.
