# AD-4404 Run the two snapshot input checks together

Every fresh code query needs the commit, dirty state and source digests.
The profile for [#2652](https://github.com/rapiddweller/archkeel/issues/2652)
shows that these checks take most of the time on a warm index.

Run the existing file checks on one worker while Git reads the commit
and dirty state. Both Git commands disable optional locks. Join the worker
before using its result. Publish the digest table only after both checks
and the core digest succeed. Keep the same identity fields and path checks.

A time-based cache can miss an edit. A persistent pool adds a lifetime
to the session. Use neither. The check still observes a working tree,
not an atomic filesystem snapshot. `test_fingerprint_hot_cache.py` covers
replacement, linked parents, recent writes and unchanged timestamps.

## Amendment 2026-12-25: one Git listing for the projects, and both Rust tools together

**Status.** Decided by the lead, 25 December 2026. Part of the fix for repeated code searches.

[AD-4463](ad-4463-answer-a-definition-search-while-the-code-index-builds.md) removed the check that
served a second query for two seconds. Since then each code query pays for one full input check. This
amendment makes that check shorter. It does not make it weaker: each query still lists, reads and
hashes each input.

1. A Discovery finds its projects in the Git listing of the same check. Before, it started a second
   `git ls-files` for the manifest names. The refusal stays the same: when Git wrote a warning, the
   search for projects refuses. An unreadable nested `.gitignore` can hold the exception that shows
   an untracked project. Without the refusal, that project is gone and no gap names it.
2. When the scope holds a Rust project, the Rust producer runs `cargo --version` and `rustup run`
   at the same time. It waits for both, so no tool outlives the check. A project of another language
   starts none of them, also when a test fixture holds a `Cargo.toml`.
3. The result of a tool is not kept for the next query. It depends on `rust-toolchain.toml`, the
   settings and overrides of rustup, the environment, `PATH` and the installed toolchains. ArchKeel
   does not know this list completely, so an old result can be wrong without a sign.

**Rejected.** To start the tools beside the file reads. The selected projects are known only after
the reads. An earlier start ran the tools for projects without Rust, and a tool that hangs stayed
after a refusal.

**Limits.**

- The check still runs `git status` for a code query. No code answer uses its result. To leave it
  out, the record `SourceInventory` must change. That record belongs to the architect.
- A system check whose contract names more inputs than the first listing reads and hashes the files
  a second time.
- Only the search for projects refuses on each Git warning. The listing itself refuses only when Git
  skipped a directory. This was so before.

**Tests.** `tests/test_mcp_one_input_check.py` (each kind of edit after repeated searches, a new
project file, two sessions, a changed core), `tests/test_mcp_rust_navigation.py` (a changed, failing
and missing tool; no tool without a Rust project) and `project_detect_tests.rs` (an unreadable
ignore file).
