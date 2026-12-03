# AD-2619: Share the Rust workspace member query

The compiler and the Rust membership survey need the same workspace
members for the same manifest. Use pinned Cargo with `--no-deps`,
`--locked` and `--offline`. Read the manifest from a neutral directory
with a sealed environment. Keep the answer or refusal for one scan,
keyed by the canonical manifest path.

The survey still works when builds are denied. Its separate dependency
resolution query answers a different question about outside code.
It reads the workspace Cargo configuration for patched sources and
resolves transitive dependencies with all features. The member query
does not need that graph or its lock file. Without a lock file, the
locked resolve fails and the member query still supplies membership.
The outside-code check then uses the conservative direct facts.
Using Cargo from `PATH` for members can give a different answer from
the toolchain that builds the compiler receipts.

The CLI control records every metadata command and its status. It
checks the shared member query and the resolve query separately. The
no-lock control proves that the resolve query cannot replace the
member query. A failed member query runs once and holds the verdict.
