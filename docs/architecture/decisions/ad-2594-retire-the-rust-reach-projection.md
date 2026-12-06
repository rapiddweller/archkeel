# AD-2594: Retire the Rust reach projection

This replaces the reach paths of AD-1047, AD-1116 and AD-1212.
The contract keeps the existing `rust_type_reach` premise identifier.

The compiler emits written sites, bindings and configuration evidence.
Linked builds still measure indirect call sites. Neither build emits a
second inventory of MIR-selected calls or modules.

The Rust worker verifies compiler receipts against the build matrix and
the snapshot. Each configuration must bind a selected module to supply
coverage. The private worker reply carries the written inventory. The
legacy reach metadata and its match count are removed.

The verdict premise uses the written inventory. The scope note gives its
verified host target. Provenance graph checks use bound doors and hold
claims of absence when inventory coverage is missing.

Cargo manifest imports describe what Cargo declares. They remain in the
source survey with their manifest evidence. The Rust model projects its
dependency graph from compiler doors only. A declared dependency with
no written use does not create an edge or a registry redirect gap for a
door rule.

The tests cover an unbound inventory, a binary with inherited methods,
an incomplete graph, and a Cargo dependency with and without a written call.
