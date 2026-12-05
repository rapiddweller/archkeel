# AD-3213 Target map waits for the shared layout

**Decision.** The Target map calls the existing Report placement interface.
It completes the scope only after ELK returns. A layout error uses the existing
partial-scope notice and retry action. The relation list receives the IDs of
the edges drawn in the selected facet. Enter selects and opens a component;
Space selects it.

**Reason.** A completed scope must not hide a pending or failed layout.
The Report and Studio use one ELK script and one placement instance per page.
The list distinguishes visible relations from relations that are not drawn.

**Alternative.** Keep an ELK copy inside the React bundle. This downloads two
copies and gives no benefit for the local Studio page.

**Limits.** Layout positions remain in memory. The TypeScript collector selects
the TSX source but cannot parse an import type in an arrow return annotation.
It also reports unobserved CSS imports and package export conditions. Those
gaps remain UNKNOWN. The parser counter-example is in
`native/typescript/src/parse_tests.rs`; TypeScript 5.9.3 accepts that form.
The call to `window.ArchkeelReportPlacement` also has unmeasured global access.
The resolver does not prove which export conditions the browser build applies.

**Tests.** `tests/test_explorer_react_flow.py` checks keyboard actions, relation
coverage, a held layout, a layout refusal and retry, and the bundle size.
