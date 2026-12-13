# AD-3631: Keep compiler upgrades separate from code queries

**Status.** Proposed for 5.0.

Rust 1.100 changes the compiler interface for imports, signatures and
crate metadata. Keep that interface in the pinned driver. Match Cargo
build scripts to the artifacts Cargo emits. A successful build alone
does not establish that each unit supplied evidence.

Use `make tsrs-compiler-check` to exercise the [native TypeScript
candidate](../../../tools/tsrs-facts/README.md) on bounded snapshot inputs.
Use current TypeScript configuration semantics. Keep Zod
3.24.2 with its original options as a refusal test. Ignoring diagnostics
changes module resolution. Compare project inputs, locations, bindings and
gaps on supported projects. Keep one production compiler and remove the old
provider when the replacement passes acceptance. Never retry a failed
analysis with a different compiler.

The [code tools](../../explorer.md#search-files-and-query-the-code-graph)
read the same published facts as impact analysis. Keep observations in a
separate store keyed by repository, snapshot and run. A runtime observation
cannot complete a missing static edge. Use `make test-mcp-code` to check
the live protocol and the snapshot boundary.
