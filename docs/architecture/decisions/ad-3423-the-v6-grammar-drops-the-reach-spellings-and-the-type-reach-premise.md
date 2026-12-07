# AD-3423: The v6 grammar drops the `door_reach` spellings and the `rust_type_reach` premise

**Status.** PROPOSED. It changes the frozen v6 grammar (AD-3405, freeze `068c980f8`). It needs the approval of the owner. Nothing in this record is applied.

## Context

The frozen v6 input still accepts three things that Doors, Windows and trusted authorization replace:

| Field | Where the frozen grammar names it |
|---|---|
| `declarations.door_reach` | `native/contract/src/node6_frozen.schema.json:924`; the alias is read in `native/contract/src/trojan_horse_reach.rs:110-130` |
| `door` (the old name of `trojan_horse` in a reach record) | `node6_frozen.schema.json:2350` |
| `declarations.premises[].name = "rust_type_reach"` | `node6_frozen.schema.json:1234`; `native/contract/src/premises.rs:31,43,52,71,152` |

ArchKeel 5.0 has no mandate to read obsolete contract generations. A spelling that exists only for an old generation is a second way to state one fact (SPOT). A premise that a person declares in the contract is not an authorization: the owner has not authorized that premise (AD-2665).

## Decision (proposed)

1. Remove `declarations.door_reach` and the record field `door` from the v6 grammar. The one spelling is `trojan_horse_reach` with `trojan_horse`, until Doors and Windows replace the record itself (a separate decision).
2. Remove the premise name `rust_type_reach` from the v6 grammar. A premise that names it is refused as an unknown value.
3. Keep the compiler observations and the coverage evidence. The collector setting `rust_type_reach` in `archkeel.toml` (`native/collect/src/config.rs:31,82,169`) stays: it asks the collector for facts, it declares no premise.

## What changes

| Part | Change |
|---|---|
| Frozen grammar | `node6_frozen.schema.json`: delete the three entries above and record the new freeze (file hash and grammar digest) in AD-3405's table |
| Generated schema and digest test | `native/contract/src/node6_schema.rs` and `node6_tests.rs` follow the new file; the digest constant changes |
| Readers | `declarations.rs:32,165` (field list, presence), `node_schema.rs:199`, `trojan_horse_reach.rs:110-130` (alias branch and its note), `node_write.rs:153` (writer), `model_declarations.rs:158` (presence flag), `premises.rs` and `version.rs:149,171` (premise name and feature) |
| Tests | `node_tests.rs`, `trojan_horse_reach_tests.rs`, `premises_tests.rs`, `user_code_tests.rs`: remove the cases that require the old spellings; add one refusal control for each removed spelling |
| Docs | the reference of the declarations and the release notes |

## What stays

Compiler facts of type reach (`native/facts/src/type_reach.rs`, `native/rust/src/type_reach.rs`), the coverage evidence, the collector setting, and the reach record `trojan_horse_reach` until Doors and Windows replace it.

## Risks

- A fixture or contract that still uses a removed spelling is refused. The inventory (INVENTORY-A) lists the occurrences; migrate each before the removal lands.
- Removing the premise name leaves a Rust contract with no way to declare the type-reach premise. This is intended: trusted authorization replaces it.

## Verification when applied

A refusal control for each removed spelling; the frozen-schema test with the new digest; the existing tests that did not name the old spellings unchanged.
