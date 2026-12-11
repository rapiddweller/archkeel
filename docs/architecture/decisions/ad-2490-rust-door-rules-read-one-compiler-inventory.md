# AD-2490: Rust door rules read one compiler inventory

Status: accepted. Decided by the owner, 2026-12-02.

Rust syntax can name the wrong provider or miss a provider that rustc selects. Under
[AD-2260](ad-2260-doors-and-windows-the-one-model.md), Rust door rules read the verified compiler
inventory. Syntax import records can still describe the source. They do not prove a dependency.

The compiler records external doors with the crate name and identity. The name belongs to the
direct provider even when the caller uses a different alias. An indirect implementation alone
does not identify the provider at an operation. That missing binding is a gap.

Cycles and indirect dependency paths use edges from one build configuration.
A failed compiler run gives UNKNOWN for rules that need the
inventory. The scan does not infer a provider from syntax when the compiler gives none.

For `unused_public`, a missing or incomplete inventory can hide a user of a Rust
item. An item without a measured user then stays UNKNOWN. A measured user still
counts. Other profiles and rules retain their own evidence.

The tests check an inferred field owner, an undeclared external crate behind an alias, failed
compiler coverage, and a cycle that exists only if two configurations are incorrectly combined.
