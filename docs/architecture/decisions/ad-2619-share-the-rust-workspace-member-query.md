# AD-2619: Share the Rust workspace member query

The compiler and the Rust membership survey need the same workspace
members for the same manifest. Use pinned Cargo with `--no-deps`,
`--locked` and `--offline`. Read the manifest from a neutral directory
with a sealed environment. Keep the answer or refusal for one scan,
keyed by the canonical manifest path.

The survey still works when builds are denied. Its separate dependency
resolution query answers a different question about outside code.
It reads the workspace Cargo configuration for patched sources and
resolves transitive dependencies with all features. It starts at the
workspace root that the member query reports. The member query starts
outside the workspace, so it does not load the workspace Cargo
configuration. It also works without a lock file. In that case the
locked resolve fails and the outside-code check uses direct facts.
Using Cargo from `PATH` for members can give a different answer from
the toolchain that builds the compiler receipts.

The CLI control records every metadata command and its status. It
checks the shared member query and the resolve query separately. The
no-lock control proves that the resolve query cannot replace the
member query. The outside-crate control holds a harmless dependency
at UNKNOWN when only the resolve query fails. A failed member query
runs once and holds the verdict.
