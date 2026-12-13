# AD-2540: Hold omitted Rust compiler items

Compare the written-door walk with rustc's inventory of items and body owners in each build.
If the walk misses a definition, emit a gap at that definition. Keep the gap in its source module.

An item can produce no doors and still be covered. Use definition IDs because counts alone can
hide a missed item behind a repeated visit. The syntax count in
[AD-352](ad-352-the-native-typescript-collector-equals-the-python-one-and-is-bundled.md)
cannot prove coverage of compiler doors.

This check detects an omitted item or body. It does not check each fact inside a visited body.
[AD-2406](ad-2406-state-rust-platform-coverage.md) still covers code that no configuration builds.

The two compiler omission probes in `tests/test_collector_native_rust_unextracted.py` skip a method
body and a bodyless method declaration. The affected rule gives UNKNOWN, and the reverse rule
still gives PASS. Each covered control gives FAIL for its forbidden dependency.
