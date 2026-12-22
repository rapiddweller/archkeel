# AD-4462 Reuse Code evidence within one snapshot

**Status.** Proposal for owner review. Extends
[AD-4448](ad-4448-keep-source-locations-local-to-each-store.md).
The [evidence budget](ad-4454-budget-evidence-collection-by-consumer-and-cost.md) applies.

## Reason

Base and Code can reuse a definition only when they agree on its identity
and plain test status. A caller query needs the coverage of its snapshot
and the exact evidence of each call. Recomputing coverage for each page
and encoding the same position many times delays the answer.

## Decision

- Report indexes relation evidence by file, line, end line and column.
  Test the coordinates in the local index before encoding a reference.
  Each store keeps its own local numbers. Symbols and review links
  retain their line keys, even when a function body changes length.
  Each source candidate keeps the producer's evidence IDs for the call
  and declaration. Window evidence retains its own IDs.
  Report joins a line preview to its original by evidence ID, file and line
  before it assigns a store number. A preview must not add a second site.
  Explorer reads the first site of each call in its own store before it
  combines the results. A missing site leaves the call without a location.
- Base and Code use the same Python test selection for plain definitions.
  Code reuses these rows and adds marker evidence. Independent selection
  made the reported count disagree with the searchable tests in HTTPX.
- Code search also needs non-local Python calls in function bodies.
  Keep their exact sites with the navigation-only bodies. A source
  candidate can name a declaration. Keep these sites out of the verified
  call index and direct call proof. Base retains its existing counts.
- A live Explorer connection keeps one coverage summary for its current
  immutable Base and Code store pair. Each query gets its own gaps. Input
  validation, snapshot handles, paging and store leases keep their owners.

## Alternatives and limits

Joining two stores by a local number can attach the wrong source file.
Dropping open calls would hide evidence. Additional call rows use space.
Read them on a Code request. Keep input validation and the existing
lease limit. A changed input can still require a full scan.

## Checks

`test_fingerprint_freshness_ttl.py` changes a source between queries.
`test_mcp_httpx.py` compares all test names with the Python syntax tree.
`nested_call_tests.rs` checks imported names, member calls and built-ins
with and without the Code index.
`test_explorer_call_projection.py` checks two calls on one line.
`test_mcp_graph.py` checks missing evidence and overlapping local numbers.
