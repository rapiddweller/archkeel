# AD-3510: Put the native workspace under src

**Status.** Proposed.

The native Rust workspace lives at `src/native`. The Python shell remains at
`src/archkeel`. The existing crate owners, public interfaces, grants and layers
stay in force.

The checkout build digest includes the native tree, the Rust compiler driver and
the source-suffix schema. Missing external build inputs refuse the check. The
sdist carries the Python shell and wheel hook, not the native sources; the wheel
still needs a prebuilt core. The hook records its digest, and the installed
shell checks that digest. This does not establish the binary’s origin.

Source evidence IDs include repository-relative paths. A move can change those
IDs. Historical snapshots keep their original identities and are not rewritten.
