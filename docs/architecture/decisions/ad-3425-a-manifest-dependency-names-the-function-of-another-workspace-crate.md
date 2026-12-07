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
   - exactly one workspace crate has that package name, and it has a library target;
   - the DIRECTORY of that crate is the directory that the manifest of the calling crate writes for the dependency
     (`path`, normalized; an inherited `workspace = true` path is relative to the workspace manifest). A package of
     the same name elsewhere is another package (`Workspace::dependency_library`);
   - the file holds no glob import (`use x::*`), no macro call in item or statement place that is no silent
     macro of `std`, no `macro_rules!` anywhere in the calling crate (a `#[macro_use] mod` brings one from another file), and none in a
     workspace crate when the calling crate has an `extern crate`, that takes the name of a silent `std` macro (it
     shadows the `std` one), no `use` of such a name, and no attribute or derive that the scan cannot read
     (`scan.concerns`). A derive of `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `Hash`, `PartialOrd`, `Ord` or
     `Default`, the attributes `derive` and `test`, add no module and are not withheld, unless a `use` rebinds the name: such a file can bind the
     dependency name to a local item, and `scan.shadows` holds none of those names;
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

**Amended after the Codex review of #2504.** The first version published a guessed binding in three cases, each with a
compiled counter-example: a glob import that binds `base` to a local module; a macro that generates `mod base`; a
dependency path outside the scan roots while an unrelated scanned package has the same name. The three rules above close
them. A call in such a file or with an unverified dependency directory stays `unresolved`. A guess is never published.

**Amended after the independent review of #2505.** A local `macro_rules!` or a `use` with the name of a silent `std` macro,
and an attribute or derive that can add items, also withhold the target. The library at the snapshot root is a valid
target (`path = ".."` from a crate below it). Each withheld call names its reason: a glob import, a macro, an attribute or
derive, or a dependency that is not one scanned library at the directory that the manifest writes. A `package =` rename
resolves through the manifest and the directory, never through the written name. `[patch]` cannot redirect a path
dependency, so it is not read. The scan does not follow a symlinked crate directory: the crate is not found, so the call
stays unresolved.

**Amended after the re-review of #2505.** The macro rule reads the whole crate, because the textual scope of a macro crosses
files. The attribute rule withholds every attribute or derive that is not in the fixed list above.
