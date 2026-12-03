# AD-1830: The core publishes the rule catalog

Status: accepted for M2.3 / NEW-18 (2026-11-30).

[AD-2622](ad-2622-preflight-system-contracts-and-publish-capability-limits.md)
adds the loader's admission conditions to catalog version 2.

## Decision

`archkeel rules --json` returns the catalog of the installed core. `archkeel rules` prints a short
list. Both commands work outside a project. The Explorer MCP tool `rule_catalog` returns the same
catalog. The MCP tool `rules` still returns the verdicts of the pinned snapshot.

The contract parser owns the rule kinds, field presence and version gates. The core adds the
support of each linked language profile. The model shares its read sets with the catalog.
The report still owns verdict rows. The catalog has no project data and gives no verdict.

The generator uses the catalog to project the rule list and required fields into each published
contract schema. A schema still owns its value shapes and conditional constraints. The generator
checks the complete field set and writes the table in `docs/rules.md`. The CLI test checks all
published versions and the generated table.

## Disagreements and resolutions

| Disagreement | Resolution |
| --- | --- |
| The unversioned schema lists 14 kinds. The old Class A table lists 21. The parser accepts 23 in current contracts. | Keep the unversioned schema for 2.1–2.4 so existing `$schema` references still work. Link to the current versioned schema, which already holds all 23. Regenerate both surfaces from the same version gates. |
| The old table omits `protocol_declarations` and `unused_public`. | List both in the generated table. The first requires Python type facts. The second can report a Dart violation but cannot certify the complete Dart inventory. |
| The documentation describes five earlier Python checks as active rules. | Mark `bounded_numeric_operand`, `catalog_argument`, `catalog_use`, `source_ownership`, and `forbidden_effect_under_condition` as not ported in every profile. Keep the earlier semantics as reference. The native evaluator still returns `rule_kind_not_ported`. |
| The parser accepts `allowed_dependency`, but the evaluator emits no verdict for it. | Keep it in the grammar. Mark the decision as refused in each profile and identify the form as a permission. It decides no door and lists no window. |
| A rule kind can be implemented without full coverage in each profile. | `decided` means the profile can give a decision for a supported form. This includes known violations from partial inventories. `refused` means the profile lacks the evidence route, or the form serves only as a permission. |
| Fields with defaults, field gates and conditional constraints describe different requirements. | List the fields the parser requires unconditionally. `forbidden_dependency.include_type_checking` is required by the native parser. `complete_requires`, `interface_boundary`, and `sibling_isolation` accept it as optional. Version gates and conditional constraints still apply. |
| Built-ins, the UML target and Class C entries appear near rules in reports or docs. | List the two mandatory built-ins separately. List the UML target as a declaration. List `covers`, `user_code`, and window approval as extensions of the reach record. None adds a contract rule kind. |

`call_owner` and `forbidden_call_argument` need live direct-call facts, which only Python supplies.
`boundary_types` and `protocol_declarations` need Python type shapes. Rust has no class facts
for `symbol_placement`. Dart and TypeScript can prove a misplaced class without the Python
class-absence receipt. TypeScript can prove a `string_literal_compare` violation despite its
partial construct inventory. Rust and Dart do not supply that construct inventory.

## Constraints

The field lists describe presence. The schema and parser still check values and combinations.
For example, `catalog_use` accepts `target` and `parameter` only as a pair. A reach record
requires a site form or name, a line or scope, and a load statement or the `user_code` form.
The catalog lists current spellings and the parsed `door` alias. Use the canonical
`trojan_horse` spelling in a user-code record. A window approval also needs the site and premise
checks in [AD-1810](ad-1810-independent-approval-closes-one-runtime-window.md).

Window kinds are link classes of a live scan: pair dispatch, dynamic import and the possible
effects on edges, symbols, selected modules or every module. A selector can narrow the list.
Missing layout input stays separate. `FIXED-RUNTIME-LOAD` lists loader windows.
`WINDOWS-ACCEPTED` lists the whole inventory and checks for unapproved windows.
The catalog changes neither the window classification nor the rules that a scan applies.
