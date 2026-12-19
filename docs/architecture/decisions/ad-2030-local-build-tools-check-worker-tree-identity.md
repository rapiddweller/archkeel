# AD-2030: Local build tools check worker tree identity

**5.0 amendment.** AD-406 removes the workers and their checks. Local build tools still
check the core's tree digest before using a cached build.

**Decision.** The core and the collector workers use the same native tree digest. The build
script embeds the digest in each executable. A local check reads the checkout with the same
hashing code and asks each worker for the digest it carries. A missing or different digest
refuses the check before a scan. The normal worker exchange and scan verdict do not change.

`make core`, including the path used by `make self-check`, reuses a cached build only after
the check. It writes `archkeel-core.tree` after a successful build and check. That stamp
remains the CI cache key and includes the source suffix table. Python fixtures check the
build they select. The Rust scan tests check their siblings in `deps/`. They build missing
workers and refuse stale workers.

Cargo can share build output across worktrees. Read the crate directory from
the running build script. A path embedded when Cargo compiled the helper can
point to a different checkout. Check the digest in the caller's checkout.

Cargo does not watch the two workspace roots. A watch at either root also watches `target/`
and can cause rebuilds with no source changes. If Cargo misses a new root input, the check
refuses the stale build. `make core` then forces the build scripts to rerun once. It writes the
stamp only if the new build passes the check.

**Rejected.** Stamp the workers from the tree key alone. A copied binary can keep an
unrelated stamp. A build script can also write a stamp before the executable links.

**Limit.** The digest includes native files, report assets, and build inputs embedded from
outside `native/`. It excludes hidden paths, links, and generated caches. It identifies source
and collector features. It does not identify compiler flags or the build profile.

**Checked by.** `tests/test_core_cache.py` exercises reuse and rebuild with the existing
core stamp. The release fixture and Rust test helper refuse a worker from another tree.
