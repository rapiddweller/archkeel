# AD-1910 Trait impl reach follows its definitions

## Context

Rust uses the trait and the self type to select an impl. A child file can hold the impl without changing which code can use it. In [#2361](https://github.com/rapiddweller/archkeel/issues/2361), the collector added a possible edge from each caller to such a file. The reach walk then followed the file's written imports. A caller with no access to the private self type gained possible paths to unrelated modules.

## Decision

Use the modules that define the self type or trait as the starting points for reach when the scan can identify them. Keep the impl file as the target of the possible call and the source of its evidence. A caller in the old definition module does not gain a separate candidate solely because the impl moved.

When the scanner cannot bound the candidates, keep the conservative set of callers. If compiler facts are available, classify each candidate pair before it can extend the reach graph. Exclude a pair only when every compiler configuration excludes it. Keep the pair if the compiler facts cannot settle it. Without compiler facts, keep the conservative behavior.

## Consequence

A moved impl can change the target and the evidence in a window. The move alone must not make unrelated callers reach the impl. A cfg-gated impl, a local trait on a foreign type, a type alias, a generic self type, and a blanket impl remain possible where code can use them.

Proof: [compiler-backed impl reach tests](../../../tests/test_cli_native_rust_impl_reach.py).
