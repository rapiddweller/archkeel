# AD-1480 A trojan horse declaration is anchored by its scope, and the line is a hint

**Status.** Accepted. Fixes #2246. Amends AD-664 and AD-1052. Measured by lane L2 in the EE ZERO package.

**Reason.** A declaration named its site by name, line and scope. Any edit above the site moved the line. The
declaration then matched nothing and the site stayed undeclared, which holds every rule: EE went from 24 to 223
UNKNOWN after 7 sites moved. A consumer had to write its records again on almost every commit.

**Decision.** No new contract key and no new schema version.
1. A record with a `scope` is anchored by the module, the form or `name`, and the scope. If the scope holds
   exactly `count` such sites (one by default), they are the sites, whatever their lines are. The `line` is a hint.
2. If the scope holds more sites than `count`, the `line` picks among them. If the line does not pick exactly
   `count`, the record is `trojan_horse_reach.ambiguous`.
3. If the scope holds fewer sites than `count` (a site moved to another function or class, or was deleted), the
   record is `trojan_horse_reach.unmatched`. Its row lists the sites of the module with that name: line and scope.
4. A record without a `scope` keeps the old rule: the `line`, if given, must equal the line of the site.
5. Nothing else changes: `loads`, `changes`, `covers`, the binding check and the premise are as before.

**Counter-examples (each is a plant in `tests/test_cli_python_trojan_horse_name.py`).**
- An edit above a module-level site: applies with the scope, and does not apply without it.
- A site that moved into a function: unmatched, never PASS, the row names `scope build`.
- Two identical sites in one function: `count: 2` applies; a third site gives `ambiguous`; one site gives `unmatched`.
- The declared site is deleted and the same text appears in another function: unmatched.
- `eval('1+1')` declared; the site becomes `eval(input())`, or `eval('1+2')`, or moves to another function, or is
  deleted with `eval(input())` added in the same function: unmatched, exit 2, no PASS.
- A stale line with two sites in the scope and no `count`: `ambiguous`.

**Statement hash.** A scope and a name do not show that the code of the site is the code that was reviewed.
`eval('1+1')` became `eval(input())` and the record still applied. So the Python collector states
`statement` for each site: 16 hex digits of the SHA-256 of the tokens of the innermost call (or the statement)
that holds the site. Whitespace, line breaks and comments do not change it; any other token does. A record can
state the same `statement` (contract 3.20.0, optional). Then the anchor is module, form or name, scope, statement
hash and `count`; the line stays a hint. An edit above the site keeps the match. An edit of the site, a deleted
site with another call added in the same function, and a collector that states no hash give
`trojan_horse_reach.unmatched`; its row prints the hash of each site of the module. A record that names a `scope` must carry
`statement`; without it the record is `trojan_horse_reach.invalid` (add the hash or drop the scope) and never
applies. A record with a `line` only keeps the exact-line match, so no old contract widens. Fail closed: a site states `scope` and `statement` only where the walk knows them
(`Walk::add`, and the text of an evaluated string). Each other path (`Site::plain`, `hazards_split`,
`pathscope`, the `reexport_ambiguity` site that has no line, TypeScript) sets `line_only` and no hash: a record
that names a scope or a hash never applies to it, and a record with an exact `line` and no `scope` still does.
A `reexport_ambiguity` site has no line, so it cannot be declared until the collector states one. The collector
hashes each statement range once for each module.

**Tests.** `native/eval/src/trojan_horse_reach_tests.rs` (three tests; a mutation that ignores the scope fails two),
`tests/test_cli_python_trojan_horse_name.py` (six plants through the release core), the hash test in
`native/python/src/survey/statement.rs`.
