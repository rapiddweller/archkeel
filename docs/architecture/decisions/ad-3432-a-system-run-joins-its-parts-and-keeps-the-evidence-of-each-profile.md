# AD-3432: A system run joins its parts and keeps the evidence of each profile

**Status.** Decided by the architect for the cutover (hard cutover to 5.0). It extends
[AD-3405](ad-3405-contract-v6-grammar-reader-and-freeze.md) (the contract tree, the parts) and
[AD-3431](ad-3431-name-budgets-are-not-carried-into-5-0.md). The first version of the join refused parts of two
profiles by name. **This record replaces that refusal:** a system of several profiles is joined and evaluated once.

## Context

ArchKeel checks itself with one root contract and parts of three profiles: Rust (`native`), Python (`src`) and
TypeScript (`studio`). A system run must give one verdict. Eval decides the complete contract once. A verdict that
is built from the verdicts of each part, or of each profile group, is excluded (AD-3405).

## Decision

1. **The parts.** A part is a component of the contract tree whose directory holds an `archkeel.toml`. The request
   `system: true` reads the root tree, finds the parts, collects each part with its own configuration, and gives the
   replies to one engine. A part that fails, or has no configuration, is a named refusal or a coverage hold. It is
   never a reduced scope.
2. **One join.** `Graph::join` joins the derived graphs of the parts. The Model owns the topology. Modules, packages,
   imports, gaps and windows are united. Edges, measures and cycles are recomputed from the union. A module name that
   two parts hold is refused (`DuplicateModule`). The join infers nothing: no collector marks an import of another part
   as external with the module name of that part (Python and Dart read targets by module; TypeScript reports a gap;
   a Rust workspace crate is local), so there is no inference to make.
3. **Parts of one profile.** The graphs of the parts are united. The namespace of the system is the SET of the
   namespaces of its parts. A module outside every namespace stays foreign. An empty namespace holds every module
   that no longer namespace holds.
4. **Evidence that belongs to the part.**
   - Joined: `linked` (true only when every part is linked), the collection states (the worse state of each stream),
     the page loads (united), the construct evidence and the public items (united, keyed by module; a construct kind
     that the parts support differently takes the stricter support, and a measured flag holds only when every part
     measured), and the profile limits when every part states the same.
   - Lost, with the hold "authority exists only per part, not joined": the written doors, the declared trojan horse
     reach, and the profile limits that differ. A rule that reads a lost authority is UNKNOWN and names the cause.
   - Absent: `scope_premise` and `rust_indirect_calls`.
5. **Several profiles (this supersedes the refusal).** The join groups the parts by profile and joins each group
   as in 3. The result keeps one graph for each profile and a union that holds the topology only. Every module has the
   profile of its part (`Graph::profile_of`).
   - **A rule reads only the evidence of the profiles of the modules that it ranges over** (`Graph::evidence_under`
     for a rule over a source, `evidence_all` for a rule over the whole contract) **and needs every one of them.** A
     `forbidden_construct` rule over the Python source does not wait for TypeScript capabilities.
   - A fact about one import or one module reads the profile of that module (`Graph::analysis_of`).
   - A capability that a rule needs holds only if every profile that the rule reads has it. A requirement that one
     profile makes (the compiler inventory) holds if any such profile makes it. The crossings of a profile come from
     the doors of that profile, or from its imports.
   - The capability check at the load of a part reads only the rules whose source lies in the namespace of that part.
     The Python rule `forbidden_construct` does not refuse the TypeScript part.
6. **A dependency across profiles** exists only as a declared `requires` or interface of the tree. No import fact
   joins two languages, so no code-level edge is inferred. A rule that needs code-level evidence of such an edge is
   UNKNOWN and names its rule id. A Python import that names a module of the other part by its scanned name is FAIL. The measures of one part do not state a system of several parts: the frame says
   `measures_state: "NOT_MEASURED"`.
7. **The frame.** A row with one proven originating part names that part; a single scan has no `part` in any row.
   A joined component-edge aggregate keeps its existing identity and count when facts come from several parts. Each
   fact names its part only when the collector origin proves it. Mixed origins do not prove one aggregate part.
   Missing, conflicting or truncated origins leave provenance UNKNOWN. The self-test lists the request and the
   contract files of every part. Readers retain valid older unqualified frames and reject conflicting identities.

   Counter-examples: two parts on one aggregate; an absent or conflicting origin; omitted facts under a budget; an
   older unqualified frame; and a cross-part edge. Preserve counts, IDs, pagination and each published source.

   A target selected from another part is an incorrect module relationship. Recompute affected module edges from
   each proven part and target with the existing identity and counting rules. An affected module-edge ID or count can
   change; unaffected module edges and component-edge aggregates keep theirs. Previously published frames do not change.

## Consequences

- A mixed system is decided by one evaluation. The Rust written doors stay with the Rust profile; the import path
  serves the other profiles.
- The call of the consumer side of a cross-language interface (Studio to Python HTTP) is declared and not measured.
- The cost is one graph for each profile beside the union. A new reader of profile evidence must say which profiles it
  reads; a reader that takes the union reads topology only.

## Tests

`model/src/graph/join_tests.rs` (the join, the profile table, the authorities, with mutations);
`eval/src/join_tests.rs`, `eval/src/joined_authority_tests.rs`;
`core/src/scan_parts_tests.rs` (the system cases over `fixtures/U-two-parts`, `U-two-ts`, `U-mixed`).

MCP and Studio page published unknown import targets beside the verification
result. Each occurrence keeps its source module, optional part, original
evidence IDs and bounds. A source link requires the typed reader's qualified
location and a digest in the same snapshot. The ruling and its counts stay
as published. Older snapshots can omit this section.
