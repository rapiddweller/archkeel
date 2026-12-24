# AD-2968: Navigate Rust code only on request

**Status.** Proposal (#2968). The owner chose the default on 24 December 2026. Amends decisions 7
and 9 of [AD-4412](ad-4412-rust-analyzer-navigation-without-a-build.md) and applies section C of
[AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md).

## Problem

A cold MCP start on a new project must be fast. The code index ran rust-analyzer for every Rust
project. The first answer waited for it, also when no reader needed a resolved call.

## Decision

1. A code index runs rust-analyzer only when the request sets `rust_navigation: true`. An omitted
   value and `false` mean the same.
2. Without the request, a Rust part of a code index states `source_calls: not_requested`. It adds
   the limitation `Rust navigation not requested: ...`. `unsupported` stays for a language
   without navigation.
3. Each answer that reads the code index then has the gap `navigation_not_requested`, and
   `coverage.next_action` names the request. An empty caller list is not proven absence.
4. The MCP tool `request_navigation` makes the request. It applies to each later code query of the
   connection, also to both sides of a comparison. The next connection starts without it.
5. The Code key contains the selection. A store with navigation and a store without it have
   different keys, so one never serves as the other. The Base store is the same for both.
6. The Rust collector resolves the written path of a call in a code index as it does in a Base
   scan. A direct call that the syntax proves is `resolved` in both stores. Before, the code index
   skipped this step and wrote each call as unresolved. The Code row then replaced the Base link.
   Navigation hid the defect, because rust-analyzer named the same target.
7. Studio gets no control. Studio reads only the Base store, and a Base scan never navigates. A
   control needs a Studio view that reads the code index first (AD-4454 B).

## Rejected alternatives

- **Keep the Base link in Report when the Code row is open.** The code index reads more source, for
  example test code. An open Code row can be a correct result, so Report must not replace it. At
  `facts_lock.rs:97` a `#[cfg(test)]` parameter shadows the called function: Base links the call,
  and the code index correctly keeps it open.
- **Navigation in the background after the first answer.** The snapshot changes while the client
  works, and the machine does work that nobody requested.
- **A parameter on `call_paths`.** The snapshot and the symbol ID of the call belong to the index
  without navigation. The parameter would refuse its own arguments.
- **A server option.** A client cannot change it when an answer shows the gap.

## Limits

- The syntax proves few Rust calls: on ArchKeel `8b5163475`, 2,974 of 67,636 Base call sites. Method
  calls on another value, calls into another crate and calls in a closure have no link until the
  request. A wider syntax resolution is separate work.
- The request scans the code again. It does not add candidates to the existing store.

## Tests

- `collectors/rust/tests/unit/written_paths_tests.rs`: a code index without navigation keeps each
  link of the Base scan. A shadowed name, two `cfg` definitions, another receiver and a closure
  stay open.
- `tests/test_mcp_navigation_request.py`: the gap and the request, separate stores in both
  directions, both sides of a comparison, and a project without Rust.
- `core/tests/unit/scan_navigation_tests.rs`: the default, the request and the explicit `false`.
- `core/tests/check_identity_tests.rs`: the standard library path enters the Code key only with
  the request.
