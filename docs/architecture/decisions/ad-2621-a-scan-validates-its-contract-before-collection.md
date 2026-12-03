# AD-2621: A scan validates its contract before collection

The core loads the root and walks its inside contracts before it starts a collector.
The contract crate checks each mount. The core supplies the bounded repository reader.
The scan keeps the depth, file count and byte limits of [AD-366](ad-366-the-inside-contract-tree-is-assembled-and-checked-in-the-contract-crate.md)
and [AD-379](ad-379-the-core-asks-the-shell-for-the-inside-contracts-and-decides-the-root-rules-of-a-tree.md).

An invalid or incomplete tree, or a rule that the selected profile cannot check,
returns a contract refusal with exit 2 and no frame. A root-only scan refuses a
mount without reading its file. The core checks capability once from the scan
configuration. If the collector starts but cannot supply evidence, the evaluator
can report a gap or UNKNOWN.

The engine and provenance reader use the tree that the core validated. Rebuilding
it from bytes would repeat work and could use a different input. A partial tree
can omit rules, so it cannot enter the engine.

The core also reads the legacy `RustTypeReach` premise from the validated root.
It passes the result to collection. Only the operator can grant build permission.

The supplied-bytes harness keeps its own input and missing-path response. The scan
does not lock the repository while it reads the tree.

[AD-2622](ad-2622-preflight-system-contracts-and-publish-capability-limits.md)
applies this preflight to all parts of a system scan before any part collects.

`scan_work_tests.rs` checks the exit code and collector count for invalid inputs.
`scan_tests.rs` counts one parse per file, one capability decision and one
collector call for a nested tree.
`policy/tree_tests.rs` checks that the reader does not load a path twice.
