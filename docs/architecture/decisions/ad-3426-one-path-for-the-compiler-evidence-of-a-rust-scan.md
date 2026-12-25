# AD-3426: One path for the compiler evidence of a Rust scan

**Status.** Proposed with the change. It needs the independent acceptance of the soundness claim below.
It supersedes the refusal part of [AD-2400](ad-2400-rust-door-rules-need-compiler-facts.md) for a run without the
permission, and it removes the legacy mode that [AD-1047](ad-1047-rust-dispatch-gaps-use-compiler-type-reach.md)
and [AD-1130](ad-1130-the-operator-allows-the-build-of-a-scanned-repository.md) left beside the derived path.

## Current selection under [AD-4406](ad-4406-measure-deeply-govern-structurally-prove-selectively.md)

The requested analysis and operator permission select compiler evidence. This replaces
points 1 and 4 of the original decision below. Core checks rule support before collection.
It does not send rule requirements to the Runner or add them to the collection key.

An authorized verification scan requests written sites and indirect calls even when
the contract only checks layout. Without permission, the Runner skips compiler receipts
and records `operator_not_allowed`. The source scan can still prove module layout.
Missing compiler bindings still hold rules that need them. Discovery and Code scans
with builds disabled record the compiler inventory as unrequested.

`test_cli_native_rust_compiler_inputs.py` checks the same receipt kinds for layout and
dependency rules. `test_cli_native_rust_capability.py` checks that adding a rule preserves
collection gaps and that the new rule stays UNKNOWN without the evidence it needs.

## Studio and MCP amendment, 19 December 2026

The owner approved one explicit operation, `collect_compiler_facts()`, for a live
verification project. Studio sends `POST /api/v1/contract/collect-compiler-facts`.
MCP exposes the same operation as a tool. Neither takes a build parameter.

Startup, Discovery, Code indexing and ordinary rescans do not start a compiler
for the project. Missing compiler evidence keeps the affected decision UNKNOWN.

The explicit operation uses the same publisher, leases and rescan lock.
On 20 December 2026 the owner authorized this explicit operation on a trusted
project when the operator has set no policy. Any explicit value other than
`1` still denies the operation. Only the Core child receives permission.
The server environment and CLI defaults remain unchanged (AD-1130). A failed publication keeps the previous view.
An identity check may reuse an approved snapshot without running the compiler.

## Written imports without compiler facts, 25 December 2026 (#3118)

**Status.** Proposed with the change. It changes point 3 of the original decision for violations only.

When no build gave compiler facts, Model takes the written imports of the source scan that every
build compiles as written. They go into the same import set that the compiler inventory fills.
`forbidden_dependency`, `sibling_isolation` and `no_component_cycles` can then give FAIL.
`complete_requires` gives FAIL when the source has no `requires` entry for the target.
The missing inventory still holds each of these rules, so none of them can give PASS.

The Rust collector states the proof in `written_binding`. A written import is proven when:

- it is a `use` leaf or a path in plain code, not in the tokens or the body of a macro;
- no attribute on it, on its item, on its module or on the target module can remove or rewrite it;
- it is no re-export, and its names lead to the target through `mod` declarations alone;
- for another crate, its first name can only mean the dependency (see below).

A path into another crate is proven only when all of these conditions hold:

- the package has edition 2018 or later;
- the path is a `use` path, or it starts with `::`;
- the manifest gives that first name to the target crate;
- neither the file nor the root file of the Cargo target declares or imports that name.

From edition 2018 on, only two things can redirect such a path without a compile error: a written item
of the file, and an `extern crate … as` in the crate root. A glob, a macro, a derive or an `include!`
that brings the same name is a compile error (E0659), and a generic parameter cannot start such a path.
A path in code, such as `dep::make()`, gives no verdict, because a generic parameter or a macro can
own its first name. On ArchKeel the rule proves 3,309 of the 4,030 written module pairs.

Each other written import stays without a verdict. A `requires` entry leaves the decision to the
compiler, because only the compiler binds the used item. `interface_boundary` stays UNKNOWN for the
same reason. A private `use` in a parent module gives the parent, as the compiler does (#3121).

`tests/test_cli_native_rust_written_fail.py` holds the counter-examples.

## Context

A Rust scan had two ways to ask for compiler facts:

1. The collector setting `rust_type_reach = true` in `archkeel.toml` (the legacy mode). In it, the premise
   `rust_type_reach` in the contract decided whether the collector asked for the written-site coverage.
   A contract without the premise got no coverage: a proven FAIL became UNKNOWN (measured in the proposal
   AD-3423 on `fixtures/P-rust-story`).
2. The rules of the contract. `Capability::requirements` derives, from the rule kinds, which rules need compiler facts.

A premise that a person declares is not an authorization (AD-2665). So the premise must not decide which
evidence a scan collects.

## Original decision before AD-4406

1. **The contract derives the evidence.** The rules decide whether the scan needs compiler facts. No key and no
   premise asks for them.
2. **The operator controls only the permission to run the compiler** (`ARCHKEEL_ALLOW_BUILD=1`, AD-1130).
3. **Without the permission no compiler runs.** Each rule that needs compiler facts is UNKNOWN. Its hold names the
   cause (`operator_not_allowed`, text "type reach not allowed by the operator"). The run is a verdict with this
   hold, not a refusal. Rules that need no compiler facts are decided as before.
4. **The collector produces the requested facts and coverage.** `RustPlan` has one mode: `bind(requirements)` sets
   `needed` and `written` from the rule set. Discovery (no contract) still asks for the positions when the build is
   allowed.
5. **The key `rust_type_reach` in `[scan]` is removed.** A configuration that holds it is refused by name, with a pointer
   to this decision. The collector has one list of removed keys (`REMOVED` in `config.rs`); the test
   `the_removed_type_reach_key_is_refused` checks the message.
6. **Eval decides conformance.** It reads the premise `rust_type_reach` of a contract only as a declared premise with
   no approved decision (AD-2665). That reader, the contract grammar and the Facts enum value `MissingPremise` stay
   until the Contract owner removes the premise name (AD-3423). The collector no longer produces `MissingPremise`.

## Original production path

The owner extended this decision for Rust signature checks (AD-4030).
`Capability::requirements` includes the explicit rule and the default rule
that `Contract::default_conformity` supplies when applicable. Neither a
second rule nor a configuration key is necessary to request the evidence.
The operator still controls the build. Without evidence, a missing local
definition cannot prove the absence of a public re-export.

| Step | Before | After |
|---|---|---|
| Entry | `archkeel validate` reads `archkeel.toml` and the contract | The same, without the key `rust_type_reach` |
| Requirement derivation | `Capability::requirements(rules)`; the premise of the contract also read (`declared_premise_id`) | `Capability::requirements(rules)` only |
| Permission | `build_allowed()`; a legacy scan without it kept a refusal receipt, a derived scan was refused at load | `build_allowed()`; without it the refusal receipt `operator_not_allowed` holds each rule that needs facts |
| Collector request | `written = premise` (legacy) or `written = !requirements.is_empty()` (derived) | `written = !requirements.is_empty()` |
| Facts and coverage | The same producer | The same producer |
| Eval | Holds on missing coverage and on an unapproved declared premise | Unchanged |

## Original claim for the review (soundness)

**Removing the premise never turns a FAIL or an UNKNOWN into a PASS.**

- The premise only changed what the collector asked for (`written`). The new request is `!requirements.is_empty()`:
  it asks for the written coverage whenever a rule needs it. Asking for more evidence cannot make a rule pass
  without evidence: Eval still holds a rule on missing coverage and on an incomplete compiler inventory.
- A proven violation stays a FAIL with its site. A declared premise without approval still holds the rule beside it
  (the flat control).
- Without the permission no receipt exists, so each rule that needs facts is UNKNOWN. This replaces a refusal
  (no verdict) with a verdict that is UNKNOWN: equal or stronger, never PASS.
- The one expectation that moved from UNKNOWN to PASS is a clean crate in a scan that has the facts. Before, the
  legacy mode without the premise did not request the coverage. Now the coverage is requested and complete, and the
  rule is decided on it. The migration controls show the same classes as the flat run.

## What changes

`archkeel-collect`: `config.rs` (key removed), `rustc_facts_preparation.rs` (`legacy`, the premise argument, the
`MissingPremise` refusal, the refusal at load), `producer.rs`, `lib.rs`. `archkeel-core`: `scan_contracts.rs` (the
premise is not read). Fixtures and the self contract lose the key. `schema/archkeel.schema.json` and `docs/reference.md`
lose the key. The grammar files of the contract are not touched.

## Schema policy

`schema/archkeel.schema.json` (`$id` `urn:archkeel:configuration:1`) loses the property `scan.rust_type_reach`. No repository rule
versions this schema: its `$id` has stayed `:1` through all 6 edits since 2026-09-14 (new keys such as `root` and the
Python target version came in without a bump). AD-345 item 6 (a published schema never changes) covers the Facts
schemas only. The key was never in a tagged release: the schema of the tag 4.0.1 does not hold it (4.0.1 has no Rust
profile); it exists only on `main` (the main build) and `release/5.0`. So the removal needs no new schema version. The
runtime refuses the old key by name, so a configuration that still holds it gets a clear message.

## Verification

`tests/test_cli_native_rust_type_reach.py`: three negative controls with the named coverage gap (no usable receipt,
a file in no module tree, a cfg gate on a module), each with a mutation. `tests/test_cli_native_rust_one_path.py`: seven controls through `archkeel validate` with a mutation for each, and two
code mutations (the collector does not ask for the written coverage; no refusal receipt without the permission).
