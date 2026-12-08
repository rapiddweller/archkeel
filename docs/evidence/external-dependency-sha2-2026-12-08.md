# External dependency `sha2` in `python` and `build-support` (2026-12-08)

Use sites (`git grep sha2`), purpose, owner of the digest, and the narrowest permission or removal.

| Crate | Site | Digest of what | Owner of the logic | Decision |
|---|---|---|---|---|
| `python` | `native/python/src/inputs.rs:16`, `:36-52` | `source_digest` of a Python request: a streaming SHA-256 over `path \0 bytes \0` of every read input | `facts::identity` owns `sha256_hex` (one call over one buffer) and `envelope::source_digest` | Remove the dependency when `facts::identity` publishes a streaming hasher (`update`/`finish`). The single-buffer `sha256_hex` is not a replacement: it would hold every source of the scan in one buffer. The call on `:44` already uses `sha256_hex`. Until then keep `sha2` here with this reason. Needs the Data owner: a new item in `facts`. |
| `build-support` | `native/build-support/src/lib.rs:42`, `Tree::digest` | the digest of the native source tree and the features, written into every collector build as `ARCHKEEL_CODE_DIGEST` | `build-support` (build scripts) | Keep. A build script cannot use `facts`: `facts` is one of the crates whose source it hashes (the digest function would be part of its own input), and `facts` would become a build dependency of every collector. Narrowest permission: external `sha2`, build-time tool, `build-support` only. |

Other crates that name `sha2` (not mine): `contract`, `facts` (`identity.rs:7`), `snapshot` (`snapshot.rs:15`, `digest`), `store`, `report`, `dart-grammar` (`examples/tree_digest.rs`, `tests.rs`). `snapshot::digest` and `facts::identity::sha256_hex` compute the same lowercase hex SHA-256: that is a duplicated rule. SPOT proposal: `facts::identity` is the one owner; `snapshot` calls it.

Reproduction: `git grep -n "sha2" -- native '*.toml'`.
