# AD-406 The core runs the collectors in its own process

**Status.** Accepted. Epic #880, issue #1095 slices 1–2, lead decision L-74. It follows AD-390 and
AD-399. It closes the entry conditions (a) and (b) of #1099 for the in-process TypeScript path.

**5.0 amendment, owner decision of 2026-12-03.** This supersedes AD-881 and AD-896.
Link all four collectors. `collect` passes a typed request and receives a typed reply on a bounded thread with a 256 MiB stack.
The store validates that reply directly. Cargo and the rustc-facts driver remain outside the core process.
The core passes their receipt metadata as typed data and continues to verify the receipt files.
The legacy Rust premise comes from the root that the core validated (AD-2621).
The wheel contains only the core executable and retains its integrity checks. Live producer trust still needs the core's own verified collector run.

A system scan runs parts in order inside one core process (`native/core/src/scan.rs`, `system_run`).
A Rust or TypeScript worker refusal used to let later parts run.
With release `panic = "abort"`, a collector panic now ends the core and loses all part results.
The owner accepted that limit and rejected a new process per system part.
The shell reports execution failure without a verdict. Handled compiler and collection errors keep their existing results.
An abort can leave private compiler receipt files. A later scan uses a different receipt directory.

`tests/test_cli_linked_collectors.py` checks all four languages with the core alone.
It also plants a release collector panic and checks that the shell rejects incomplete or old output after an abnormal exit.
`tests/test_collector_native_wheel.py` checks the wheel's native members and its linked collector inventory.

**Original decision, with earlier amendments.**
1. New crate `archkeel-collect` between `archkeel-core` and the collectors. It is the only crate
   that names a language. One function, `scan`, takes the scan identity and gives the validated
   reply and the contract bytes, or a `Refusal` that names a part. No plugin and no trait.
2. The core sends typed requests to the collector libraries. Each library gives `typed_reply` through
   the typed sink of the wire (`archkeel_wire::typed`).
3. The store gets a second front door, `ingest_typed`. It runs the one validation function of
   the byte door (`validated`); nothing else makes an `Ingested`. The decode holds no value
   check: the one such check (an analyzer failure has the area `analysis_coverage`) is
   `Record::invariants`, which `validated` runs for both doors. The store makes no producer
   claim (another adapter name is accepted, as in the Python codec).
4. New request kind `archkeel-core scan`, protocol `archkeel-core-scan-1`. It carries `root`,
   `config`, `git_head` and `dirty`, and no reply, digest, root list or trust field
   (`deny_unknown_fields`, exit 2). `archkeel-collect` reads the configuration and the contract,
   checks the paths as `load_config` does, derives the request of the shell (8.0.0, or 9.0.0
   with the test scope) and calls the linked collector. The core reads the inside contracts through
   the same reader, in the rounds and with the bounds of the shell (AD-379).
5. Trust: `Producer::Trusted` comes from the fact that the core ran the linked collector itself
   (`scan::in_process`). The reply must have the profile that ran, name its adapter and have the
   code digest of the build; each of the three has its own test. `check::stage_one_shell_trust` stays the only trust path of the check
   request; the scan request takes no reply bytes at all.
6. Shell. With `--native-core`, a TypeScript or Rust `report` with the bundled collector sends the scan
   request first. The shell compares the derived request with the request that it sent to its
   own collector, field by field; a difference is a named gap. Stage 1 stays on: Python decides
   the same run and a difference is exit 2. A frame that names a part sends the run to the check
   request. `check` stays on the check request: its contract comes from Git (AD-399).
7. Configured collectors are refused by name. Only `core` uses `collect`.
   `collect` calls the four collector libraries. A collector uses no store or core-side crate.
8. #1099 (a): the wheel builds the whole workspace without a feature, and `cargo tree` shows the
   collector without `dump`. A build with a test feature is a refusal (`build`), because `dump`
   reads planted faults from the environment. The code digest stays the digest of the sources.
9. #1099 (b): a survey charges each directory entry before the collector starts: more than
   100 000 entries, a directory deeper than 256 levels or more than 1 GiB of files is a refusal
   (`work budget`). It follows no symlink. The collector runs on a thread with a 256 MiB stack.
   A panic of a test build is a refusal. In the release build a panic aborts the core, as a stack
   overflow or an allocation failure does. The shell refuses an abnormal exit before reading a frame.

**Reason.** A reply that passes through the shell is the word of the shell (AD-390). Stage 2
needs facts that the core made itself.

**Rejected.** The core spawns a verified binary (the digest beside it proves nothing). Bytes in
a buffer. A trust field in the scan request. The core runs `git` (`PATH` would choose it).

**Limit, amended by AD-422.** The shell chooses `root` and `config`. `collect` derives HEAD and dirty
through fixed Git. Optional request provenance is checked. Core-only renders without a Python verdict.
The survey bounds the repository; AD-420 bounds work inside the collector. The default stays off.

**Needed before stage 2.** (1) Zero rules must give UNKNOWN: `report::rule` writes a PASS frame
with zero rules (`native/report/src/ruling.rs`); today the shell refuses that frame. (2) A memory
bound on the scan path: AD-420 resolves #1111 with linear input, depth and distinct-input bounds.
The release tests hold both deep-input cases below 128 MiB and require a typed refusal.
**Stage 2 also needs.** A lead decision to stop the Python run. Work budgets inside the
collector. `dirty` from the core. `check` with the base reply and the contract from Git in the
core. The native evidence rendering. The other two profiles.

**Tests.** `native/collect/src/*_tests.rs`, `native/core/src/scan_tests.rs`,
`native/wire/src/typed_tests.rs`, `native/store/src/validate_tests.rs`,
`tests/test_cli_native_core_scan.py`, `tests/test_native_self_contract.py`,
`tests/test_native_self_rules.py`.
