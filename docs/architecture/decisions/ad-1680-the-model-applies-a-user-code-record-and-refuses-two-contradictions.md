# AD-1680 The model applies a user-code record and refuses two contradictions

**Status.** Accepted (owner approved `designs/USER-CODE-SITE.md`). Step 3 of 4 of #2239. Follows [AD-1500](ad-1500-a-contract-declares-a-user-code-execution-site-under-a-named-premise.md) (the namespace fact) and [AD-1620](ad-1620-a-contract-states-a-user-code-site-and-its-premise.md) (the contract form).

**Decision.**
1. A user-code record that matches a site applies like a declaration with no `loads` and no `changes`: the gap leaves the scope, no edge is added.
2. A PASS that rests on it reads `PASS under premise user_code_outside_product (user-code site <id>)`. The record is not counted as a declared reach. The premise row is the declared premise `user_code_outside_product`, with the record id as subject.
3. The record is refused (not applied, `trojan_horse_reach.invalid`, the rules stay held) when the namespace fact of the site is `shared` or `default`, or when the module of the site holds an `import_system_change` site. `fresh` and `unknown` stand: the premise is a claim, not a proof.
4. The fact `GapData.import_system` is in-process only (`#[serde(skip)]`). The frame row gets the optional boolean `user_code`.

**Tests.** `tests/test_cli_python_user_code_site.py` (release core): fresh and unknown namespace pass under the premise words; default, `globals()`, `vars()`, `locals()` and an import-system write refuse the record. Unit tests for the words and the problem texts in `native/model`.

**Not done yet.** Fixtures for the five counter-probe rows and the CE measurement (step 4).
