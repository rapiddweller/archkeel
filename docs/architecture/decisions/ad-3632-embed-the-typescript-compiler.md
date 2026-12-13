# AD-3632: Embed one TypeScript compiler

**Status.** Implemented for 5.0. Supersedes the Node provider in AD-3420 and AD-3630.

Use the same pinned tsrs program for scans and navigation. The core digest
identifies the compiler and libraries. Running a project compiler could change
the result and execute project code. No second compiler retries an error.

A missing base configuration stops publication. A project reference needs
separate evidence. Keep its gap. The collector shares the host scan budget.
Studio uses the compiler for type checks and esbuild for assets. CSS declarations
describe the imports. The bundle check verifies that the files resolve.

An installed dependency can pass a loader to other code. Report the first
escaping use and each affected import. A guard alone cannot load a module.
See [loader cases](../../../src/native/typescript/src/compiler/imports/tests.rs)
and [project cases](../../../src/native/typescript/src/compiler/current.rs).
Run `make typescript-compiler-check` and `make studio-ui-check`.

The architect approved the ten direct compiler crates and the two snapshot
operations in AD-3631. The 19 transitive license exceptions in
[deny.toml](../../../src/native/deny.toml) apply only to the reviewed versions.
