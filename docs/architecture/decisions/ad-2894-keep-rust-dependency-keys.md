# AD-2894: Keep the written Rust dependency key and selected member

**Status.** Proposed for review. Amends AD-2879.

## Problem

`local_base` and `other_base` can name the same package at different paths.
One path per package loses the local import. Selecting the library by package name
again can link a call to a different member.

## Decision

The manifest records the destination by the key that Rust source uses.
`Workspace::dependency` selects the scanned member by directory and package.
The module walk uses its root. The analyzer carries its index into the crate graph.
An outside path stays external. A conflicting key gives a named import gap and a
navigation limitation. The collector does not choose between conflicting destinations.

## Evidence

`manifest_tests.rs` checks aliases, registry entries and outside paths.
`crates_tests.rs` checks the import and the gap. `analyzer_tests.rs` checks two
same-named members and a conflicting key. Navigation links remain candidates.
