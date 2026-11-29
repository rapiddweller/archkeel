# AD-1620 A contract states a user-code site and its premise

**Status.** Accepted (owner approved the design 2026-11-28; `designs/USER-CODE-SITE.md`). Step 2 of 4 of #2239; step 1 is [AD-1500](ad-1500-a-contract-declares-a-user-code-execution-site-under-a-named-premise.md). Extends [AD-664](ad-664-a-contract-can-declare-the-reach-of-a-door-site.md) and [AD-764](ad-764-a-pass-that-rests-on-a-premise-of-the-contract-reads-pass-assuming.md).

**Decision.**
1. **Version.** Contract schema 3.23.0 adds the field `user_code` of a `trojan_horse_reach` record and the premise name `user_code_outside_product`. An older contract that uses either is refused by name.
2. **Shape.** `user_code: true` is allowed for the forms `eval`, `exec` and `compile` only, named by form (not by `name` or `count`). `loads` and `loads_from` must be absent. `changes` must be present and empty. A record that breaks one of these is a contract error, so it is never applied.
3. **Premise.** A contract with a user-code record must declare `user_code_outside_product` in `declarations.premises` (with `rationale` and `provenance`). The premise reads: the code that the site runs is user input; it adds no product edge and changes no product module, no `sys.modules` entry, no import hook and no builtin.
4. **Schema.** `schema/architecture-contract-3.23.schema.json` states the same shape (`if user_code then ...`). A shipped schema test lists it.
5. **Effect in this step.** The model is not changed. It applies a user-code record as it applies any record with no `loads` and no `changes` (AD-664): the gap leaves the scope, and a PASS that rests on it reads "PASS under N declared reaches". So a verdict can move toward PASS for a contract that uses the new field; no contract uses it yet, and the version 3.23.0 is not released. Step 3 adds the user-code words, the premise row and the two refusals (a shared or default namespace, an import-system write in the module of the site). Until then a user-code record is as unguarded as `loads: []` and `changes: []` are today.

**Tests.** `native/contract/src/user_code_tests.rs`: each form parses and keeps the flag; an ordinary record writes no flag; eight malformed records are refused (no premise, version, other forms, a name, `loads`, `changes`); the premise needs 3.23.0. The schema was checked against the same six records with a JSON-schema validator.
