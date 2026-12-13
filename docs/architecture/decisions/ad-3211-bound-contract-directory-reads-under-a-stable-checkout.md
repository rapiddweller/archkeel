# AD-3211: Bound contract directory reads under a stable checkout

## Decision

Collect checks repository paths and bounds directory listings and file reads. The directory
reader refuses existing links in paths that it reads and does not descend into directory links.
Use it with a checkout whose directory structure stays stable during the operation.

Slice 1 uses the Core `contract` mode to display the Target. Its revision identifies changes
that the display does not show. In Slice 3, the same mode must provide a `read` operation that
returns the complete typed node documents for editing and writing. It must preserve every
node field, rule parameter and declaration value that the grammar accepts.

## Limit

`ContractFiles::read` and `read_inside` call `Root::read`. That method checks the canonical
path, then opens it by name. Both the old reader and the directory reader have a gap between
the path check and the operation on that path. Another process can replace a checked parent
with a symbolic link. A later check can refuse some changes, but cannot undo an open or listing.
It cannot detect a directory that changes and then changes back between checks.

Rust 1.97 `std` does not provide a directory-relative no-follow open and listing on macOS and
Linux. A final-segment no-follow flag leaves the parent path exposed. Collect has no dependency
that supplies the required operations. `libc` is present in `Cargo.lock` as a transitive
dependency; Collect does not use it, and the workspace forbids unsafe code.

## Owner question

Choose whether to require a stable checkout or approve a directory-handle API before an
operation accepts a checkout with concurrent untrusted writers. The contract revision does
not certify a stable or authorized checkout.

The static tests in `native/collect/src/repository_directory.rs` check links inside and outside
the repository. They do not prove containment during a concurrent path replacement.
