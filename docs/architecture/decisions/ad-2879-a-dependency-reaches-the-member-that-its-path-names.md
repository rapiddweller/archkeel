# AD-2879: A Rust dependency reaches the member that its manifest path names

**Status.** Accepted by the lead on 17 December 2026 (step 1 of the AD-4412 measurement plan).

## Problem

The Rust collector mapped a dependency to a scanned crate by its package name. A `path`
dependency outside the scan with the name of a scanned crate then became that crate. The import
edges and the rust-analyzer crate graph pointed at the wrong code:

```
crates/app/Cargo.toml:  base = { path = "../../external/base" }
crates/base/            an unrelated scanned crate with the same name
app:  base::f()  → ns.base.f   (wrong)
```

## Decision

1. `manifest.rs` records the directory of each `path` dependency, relative to the source tree.
   An own path starts at the crate, an inherited `workspace = true` path at the workspace
   manifest. A path to the root of the tree gives `""`, the `dir` of a root crate. A path
   outside the tree gives no directory. Two different paths for one package give none.
2. `Workspace::member_of(krate, package)` is the one decision: the scanned member at that
   directory with that package name, or none. An import, a module walk, a route walk and the
   rust-analyzer plan use it.
3. A registry name keeps the #946 rule. Cargo can redirect a registry entry, but not a path.

## Consequences

- An import through an outside `path` dependency is an external import, not an edge into a
  scanned crate. This can move a FAIL to a PASS for an edge that was wrong. The verdict sweep
  of #2879 showed no change on the repository and its fixtures.
- rust-analyzer links no call into a scanned crate that the dependency does not name.

## Tests

`crates_tests.rs`, `manifest_tests.rs` and `analyzer_tests.rs` (the names are in the PR text).
