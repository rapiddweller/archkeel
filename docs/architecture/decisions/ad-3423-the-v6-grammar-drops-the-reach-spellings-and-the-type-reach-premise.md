# AD-3423: The v6 grammar drops the `door_reach` spellings and the `rust_type_reach` premise

**Status.** PROPOSED. It changes the frozen v6 grammar (AD-3405, freeze `068c980f8`). It needs the approval of the owner. Nothing in this record is applied.

## Context

The frozen v6 input still accepts three things that Doors, Windows and trusted authorization replace:

| Field | Where the frozen grammar names it |
|---|---|
| `declarations.door_reach` | `schema/archkeel-contract-6.schema.json:924`; the alias is read in `native/contract/src/trojan_horse_reach.rs:110-130` |
| `door` (the old name of `trojan_horse` in a reach record) | `schema/archkeel-contract-6.schema.json:2350` |
| `declarations.premises[].name = "rust_type_reach"` | `schema/archkeel-contract-6.schema.json:1234`; `native/contract/src/premises.rs:31,43,52,71,152` |

ArchKeel 5.0 has no mandate to read obsolete contract generations. A spelling that exists only for an old generation is a second way to state one fact (SPOT). A premise that a person declares in the contract is not an authorization: the owner has not authorized that premise (AD-2665).

## Decision (proposed)

1. Remove `declarations.door_reach` and the record field `door` from the v6 grammar. The one spelling is `trojan_horse_reach` with `trojan_horse`, until Doors and Windows replace the record itself (a separate decision).
2. Remove the premise name `rust_type_reach` from the v6 grammar. A premise that names it is refused as an unknown value.
3. Keep the compiler observations and the coverage evidence. The collector setting `rust_type_reach` in `archkeel.toml` (`native/collect/src/config.rs:31,82,169`) stays: it asks the collector for facts, it declares no premise.

## What changes

| Part | Change |
|---|---|
| Frozen grammar | `schema/archkeel-contract-6.schema.json`: delete the three entries above and record the new freeze (file hash and grammar digest) in AD-3405's table |
| Generated schema and digest test | `native/contract/src/node6_schema.rs` and `node6_tests.rs` (`include_str!("../../../schema/archkeel-contract-6.schema.json")`) follow the new file; the digest constant changes |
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

## Exact semantics of the replacement (still PROPOSED)

The owner does not approve this decision until its semantics and counterexamples are available. They are here. File and line references are for `release/5.0` `7885ddcbe`.

| Removed | What produces the guarantee today | What produces it after the removal |
|---|---|---|
| `door_reach`, `door` | The reader maps the old spelling to `trojan_horse_reach` (`contract/src/trojan_horse_reach.rs:110-130`). One meaning: `decide_reach` (`eval/src/premises.rs:74`, `selected_reach` `:121`) matches the declaration to an observed site. A matched, unapproved reach gives the hold `trojan_horse_reach has no approved decision` (`eval/src/decide.rs:196`), so a rule that could pass is UNKNOWN. | The same code path, with the one spelling `trojan_horse_reach`. The alias adds no verdict: the old spelling is refused with a named reason (unknown field). Doors and Windows replace the record itself later (a separate decision). |
| premise `rust_type_reach` | A declared premise without an approved decision holds the rule: `with_declared` (`eval/src/decide.rs:121`), the text `rust_type_reach is declared but has no approved decision` (`decide.rs:185`), `add_holds` (`decide.rs:169`): a passing rule becomes UNKNOWN; a FAIL stays FAIL with the hold beside it (AD-2665). | No premise. The contract that names it is refused when it is read (unknown value), so the run gives no verdict at all: stricter than UNKNOWN, never PASS. Trusted authorization (O1, O2: the protected Git review of the revision) replaces the human decision that the premise could not give. Until O1 and O2 exist, nothing authorizes it. |

The compiler evidence does not depend on the premise in the build mode: `bind(premise, requirements)` (`collect/src/rustc_facts_preparation.rs:79-98`) refuses a Rust door rule when no compiler facts are configured, and the `premise` flag changes `written` only when `legacy` is true. Which runs use `legacy` is **not established here**: open point 1.

## Counterexamples

| Input | Verdict today | Verdict after |
|---|---|---|
| `fixtures/P-rust-story/architecture-contract.json`: premise `RUST-FACTS` (name `rust_type_reach`), rule `RESERVATION-NO-STOCK`, no violation observed | UNKNOWN: `rust_type_reach is declared but has no approved decision` | refused when read: `premise name rust_type_reach is not a value of the v6 grammar` (no verdict) |
| the same fixture with the observed violation (`core/src/scan_explorer_tests.rs:215`, `an_observed_rust_failure_does_not_publish_a_pass_premise`) | FAIL with the cited site, premise hold beside it | refused when read. **Not turned into PASS.** If the author deletes the premise to get past the refusal, the observed violation is the evidence and the rule stays FAIL (the violation does not depend on the premise) |
| a contract with `door_reach` and `door` (`contract/src/trojan_horse_reach_tests.rs:8-13`) | parsed with a note; unapproved reach: UNKNOWN | refused: unknown field `door_reach`. The same input spelled `trojan_horse_reach` and `trojan_horse` gives the verdict of the first column |
| **the case that must not become PASS:** a rule that is UNKNOWN today because of the premise hold; the author deletes the premise | UNKNOWN | the rule is judged on its evidence only. It can pass only when the compiler facts are complete: without them admission refuses (`rustc_facts_preparation.rs:79-98`), with incomplete facts the rule keeps its own UNKNOWN. **Control to add before approval:** this fixture without the premise must give UNKNOWN or a refusal, never PASS. It is not proven yet: open point 2 |

## Guarantees that stay, and the control that proves each

| Guarantee | Control |
|---|---|
| Compiler observations stay (`native/facts/src/type_reach.rs`, `native/rust/src/type_reach.rs`, the collector setting at `collect/src/config.rs:169`) | the existing collector tests for type reach; one fixture run with `rust_type_reach = true` and no premise still collects the facts |
| Coverage evidence stays: an incomplete scan gives UNKNOWN, never PASS | the existing `scope_holds` and gap controls (`WINDOWS-ACCEPTED`, `eval/src/builtin.rs:104`); an open window is a FAIL (`builtin.rs:133`) |
| Current-verdict enforcement stays: a rule is judged now, by the code and the contract, with no stored result | the real-entry controls of #2496 (`core/src/scan_v6_tests.rs`): FAIL at the site, PASS, named UNKNOWN |
| No declared text authorizes anything | `decide.rs:121-185` today; after the removal the authorization is the Git review (O1, O2), a separate decision with its own controls |

## Open points before the owner can approve

1. (Answered below.) `legacy` is the collector setting `rust_type_reach = true` of `archkeel.toml` (`collect/src/producer.rs:27`). In that mode the premise decides whether the compiler is asked for written-site coverage (`collect/src/rustc_facts_preparation.rs:89-93`). The self contract (`native/archkeel.toml`) and the fixtures `P-rust-story` and `R-rust-inferred-field` run in that mode.
2. The control of the last counterexample (the premise deleted, the verdict must not become PASS) is described, not run.
3. Who migrates the fixtures that name the premise (`fixtures/P-rust-story`, `fixtures/R-rust-inferred-field`) and the self contract.

## Migration through the real `archkeel validate` (demonstrated, 2026-12-07)

An old declaration removed and the old document refused is not proof of equivalent enforcement. I migrated `fixtures/P-rust-story` (premise `RUST-FACTS`, rule `RESERVATION-NO-STOCK`) to a marker-6 root `.archkeel.json` without the premise, with `archkeel.toml` unchanged except `contract = ".archkeel.json"` (`rust_type_reach = true` stays: compiler evidence is preserved). Every run is `archkeel validate` through the stamped core of #2496 or the patched debug core named in the table; the compiler facts need `ARCHKEEL_ALLOW_BUILD=1`.

| Case | Flat contract with the premise | Migrated, collector unchanged | Migrated, collector change below |
|---|---|---|---|
| violation present, compiler facts allowed | FAIL: `RESERVATION-NO-STOCK: inventory.inventory.reservation -> inventory.inventory.stock (src/reservation.rs:5)` | **UNKNOWN**, 3 of 3 rules: `Missing Rust written site coverage`. The FAIL is lost | **FAIL** with the same site (`src/reservation.rs:5`) |
| violation removed, compiler facts allowed | (not run) | not run | the rule is decided and passes (1 of 3 rules waits: `WINDOWS-ACCEPTED`, incomplete indirect call coverage, which the flat run also reports) |
| compiler facts not allowed (missing capability) | not run | UNKNOWN | **UNKNOWN**, 3 of 3 rules (`the collector reports 1 coverage gap`): never PASS, with or without the violation |

**Finding.** Removing the premise alone does not give the same verdict class. In the legacy mode the premise is what makes the collector ask for the compiler positions (`written = premise`, `rustc_facts_preparation.rs:89-93`). Without it the rule gets no written-site coverage and a true FAIL becomes UNKNOWN. That is the safe direction (never PASS), but it loses enforcement, and it would hit the self contract too.

**Collector change that this proposal needs first.** `RustPlan::bind` must not read the premise: `written = legacy || !requirements.is_empty()`. I built a debug core with this one-line change (the source was restored; nothing is committed) and ran the table above. With it the migrated contract gives the same verdict classes as the flat contract: FAIL with the site, a decided pass when the violation is removed, UNKNOWN when the compiler capability is missing. Compiler observations (`rust_type_reach = true`), coverage evidence (the UNKNOWN rows) and current-verdict enforcement (the FAIL is judged on the code now) are all preserved.

**Still open before the owner can approve.** (1) The collector change is a separate, reviewed change with its own controls; this record applies nothing. (2) The `door_reach` counterexample is argued from the code path only (the alias maps to `trojan_horse_reach`); a real run of a migrated `trojan_horse_reach` contract is not done. (3) The self contract and `R-rust-inferred-field` are not migrated or run. (4) The valid case of the flat contract and the missing-capability case of the flat contract were not run for comparison.
