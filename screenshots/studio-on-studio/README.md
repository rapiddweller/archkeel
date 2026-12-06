# Studio on Studio (read-only, real data)

- Source: `studio/` of PR #2470, `a42df19c0` (the `studio/src` tree is identical at `e443124fe`; later commits change tests only).
- Command: `archkeel studio --root <scratch copy with real node_modules> --config studio/archkeel.toml`. Collector: the current TypeScript collector. Snapshot `66da14eb`, a Verification. No fixture data.
- Not used: Contract v6, the Rust compiler optimization.

| File | Shows |
|---|---|
| 1-system-declared | 12 components in 3 layers (startup, presentation, foundation), permitted dependencies, public and module counts |
| 2-system-imports | 70 observed import lines between the components, x-counts |
| 3-component-workspace-modules | `workspace`: its 7 modules, 106 relations in the facet |
| 4-module-scope-empty | scope of `workspace-state.ts`: **no operation or type is published as a map item** |
| 5-module-inspector-surface | Inspector: responsibilities, member types and declaration evidence **not published**; observed definitions 0 of 0 |
| 6-verification-rules | verification: FAIL (1 window, `App.tsx:152`); 4 rules UNKNOWN; 3 PASS |

Source evidence: the Inspector opens `studio/src/app/workspace-state.ts` with line numbers ("Open source").

## Missing information, by boundary
- Collector -> snapshot: no operations, signatures, parameter or result types, or member types for TypeScript modules (4, 5). Banner: "Snapshot coverage incomplete or unknown".
- Publisher -> Studio: 545 underlying relations at system scope (115 in `workspace`) are "not drawn by the publisher".
- Contract -> Studio: responsibilities and forbidden responsibilities of modules are not published (5). Declared public surface of components shows counts only.
- Naming: TypeScript module ids carry escapes (`workspace_x2d_state_x2e_ts`), card labels truncate to `studio.studio.src.app.…`.
- Verification: 4 of 8 rules are UNKNOWN, because the collector cannot bound the 1 window and the dependency edges that pass through it.
