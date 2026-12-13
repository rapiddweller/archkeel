# AD-3631: Keep compiler upgrades separate from code queries

**Status.** Proposed for 5.0.

Rust 1.100 changes the compiler interface for imports, signatures and
crate metadata. Keep that interface in the pinned driver. Match Cargo
build scripts to the artifacts Cargo emits. A successful build alone
does not establish that each unit supplied evidence.

The TypeScript collector owns the ten pinned tsrs crates. The architect
approved these dependencies and snapshot access through `bounded` and
`Snapshot::open_root` for 5.0. The core includes the compiler and libraries.
Run `make typescript-compiler-check` for the [acceptance tests](../../../src/native/typescript/src/compiler/current.rs).
Use current TypeScript configuration semantics. Keep Zod
3.24.2 with its original options as a refusal test. Ignoring diagnostics
changes module resolution. Compare project inputs, locations, bindings and
gaps on supported projects. Use only the embedded compiler. Never retry a failed
analysis with a different compiler.

The [code tools](../../explorer.md#search-files-and-query-the-code-graph)
read the same published facts as impact analysis. Keep observations in a
separate store keyed by repository, snapshot and run. A runtime observation
cannot complete a missing static edge. Use `make test-mcp-code` to check
the live protocol and the snapshot boundary.
