# AD-3419: One JSON Schema is the authority for the Studio map reply

**Status.** Accepted. First instance: the reply of `GET /api/v1/map`. Python and Studio both adopt the schema.
- Python: the schema, the projection and the Python tests.
- Studio: `studio/generate-schema.mjs` (run by `tools/studio_ui.py`) writes the types (`json-schema-to-typescript` 16)
  and the validator (`ajv` 8 standalone, served as `/map-page-validate.js`). Both files are tracked, and the check rewrites and compares them.
  `MapResponse`, `MapEdge`, `RelationOrigin`, `StudioCoverage` and `DeclaredUml` come from the generated types.
  `isMapPage` calls the generated validator and keeps only the checks that depend on the request.
- Second use (25 December 2026): Studio generates the type and the validator of `NavigationBinding` from
  `archkeel-core-frame-2.schema.json`. The hand-written check knew three of its six kinds, and one row with another
  kind refused the whole page of relations.
- Left open, by point 5: the symbol record is open in the schema. `StudioItem` and `StudioEdge` stay hand-written
  for their `TypeShape` and vocabulary checks and for the replies that are not the map. They go when the schema closes
  the symbol record and the other replies get a schema.

**Problem.** Three descriptions of the map reply drift apart: the private Python `TypedDict`s, the TypeScript
interfaces and guards of Studio, and the real reply. On three real replies of the Studio snapshot, Python sent 7 edge
keys and 12 node keys that no Studio type declares, 11 of 24 edge keys that Python's own `_MapEdge` did not declare,
and `total` was `null` where Python typed `int`.

**Decision.**
1. `schema/studio-map-page.schema.json` (JSON Schema draft-07) is the one authority for the reply. A key in
   `required` is always present. A type that names `null` can be null. A key outside `required` can be absent.
   An object is closed: a key that no property names is refused. The schema is committed, like the frame schema.
2. The Python `TypedDict`s `MapNode` and `ScopedEdge` stay as typed code. A test equates their declared keys and
   required keys with the schema. A projection at the page boundary (`publish_fields`) keeps only the declared keys of
   a structural node and of an edge.
3. A test checks real replies (components, modules, hierarchy with symbols, requires and call edges) against the
   schema, and rejects mutated replies.
4. Studio generates its TypeScript types and its validator from this file at build time (`json-schema-to-typescript`
   and `ajv` standalone, dev dependencies only). The generated files are tracked. Studio keeps the
   request-dependent checks that a schema cannot state. This part is the Studio owner's change.
5. A symbol record in `items` follows the published Symbol of the frame schema. This first instance types its
   known keys and leaves the record open; `TypeShape` follows the Facts schema. Closing symbols is the next instance.

**Why not generate the schema from Python.** `pydantic` is in the development environment, but it refuses the
repository's `typing.TypedDict` on Python 3.11. The fix would import `typing_extensions` into product code, which has
no dependencies.

**Keys that Python sent and Studio did not declare: decisions.** The 19 keys are 7 edge keys and 12 node keys of
the three measured replies. Checked at Studio head `e24c0bad5` and at this branch: no Studio source, no MCP or agent
code and no map test reads any of the removed keys from a map reply. The matches that a text search finds are other
structures: `external_imports.packages` and `parts[].facts` of the coverage, `declaration_evidence[].evidence_id`,
`edge.provenance` of an edge (kept in the schema), `identity.contract_digest` of the overview (AD-3418), the
`relations` and `evidence` operations (they keep `facts`, `facts_truncated`, `rules`, `evidence_id`), and
`topology["modules"]` of the frame (`ownership`, `component`, `exact_modules`).
- Published (a Python test or the Python type reads them): `relation_id`, `owner`, `part_ownership`, and in coverage
  `gaps` and `verdict`.
- Removed from the map reply (the key stays in the stored body and in the `relations`, `evidence` and verdict
  operations): edge keys `contract_digest` (47 copies of one value; the digest is in the overview `identity`, AD-3418), `edge_id`,
  `facts`, `facts_truncated`, `imports`, `rules`; node keys `component`, `contract_digest`, `evidence_id`,
  `exact_modules`, `ownership`, `packages`, `part_candidates`, `planned_public`, `provenance`.
- Not removed: `fact_id` stays on symbol records (it is the symbol's own identity). It is removed from structural nodes.
- Effect on the Studio snapshot: 8.0 % to 15.5 % of the reply bytes.
- `declared_uml` is omittable only: Python never sends `null`.

**Rejected.** A generated schema from `TypedDict` (see above). A second allow-list in Python that duplicates the
schema (the `TypedDict` is the one code-level list, and a test ties it to the schema).

**Check.** `tests/test_explorer_transport_schema.py`.

**Correction (found by the Studio adoption).** The schema typed `MapSymbol.kind` only as `{not: {enum: [...]}}`. A
generator reads that as an object type, and a validator accepts a number. The schema now states `"type": "string"` for
it. `tests/test_explorer_transport_schema.py` holds a control: a symbol reply with a non-string `kind` is refused. It
fails without the line.
