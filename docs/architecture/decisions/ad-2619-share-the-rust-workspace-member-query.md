# AD-2619: Share the Rust workspace member query

The compiler and the Rust membership survey need the same workspace
members for the same manifest. Use pinned Cargo with `--no-deps`,
`--locked` and `--offline`. Read the manifest from a neutral directory
with a sealed environment. Keep the answer or refusal for one scan,
keyed by the canonical manifest path.

The survey still works when builds are denied. Its separate dependency
resolution query answers a different question about outside code.
Using Cargo from `PATH` for members can give a different answer from
the toolchain that builds the compiler receipts.

The CLI control records the command on compiled, denied-build and
survey-only paths. A failed query also runs once and holds the verdict.
