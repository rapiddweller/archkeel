# AD-4555 Hold `complete_requires` when the member reads were not checked

**Status.** Proposed. Fixes #3219 and #3221. It extends AD-512, AD-4112 and AD-4114.

**Problem.** A contract can restrict the members of a type. Other components can then hold a value, but must not
read the restricted members. ArchKeel finds a read in the symbol table: the list of definitions and their uses.
When the table was missing or refused, only a grant with `uses` gave UNKNOWN. All other restrictions were
skipped without a word, so a forbidden read gave PASS. The lookup returned an `Option`, so a reader could skip it.

**Decision.**
1. The lookup returns the table or one reason of the type `MissingSymbols`: `NotCollected`, `NoMemberReads`,
   `NotRequested` or `Refused`. Each reader names the reason or prints it.
2. A profile (the code of one language) without checked member reads holds `complete_requires` as UNKNOWN when
   the contract restricts a member. The restrictions are: a grant with `uses`, an `opaque` type, a record with
   `projection`, a planned method, and a type that only the signature of a granted operation names.
3. The reader needs no grant to the owner, because a value can reach it through a third component.
4. The contract asks for the table in each of these cases and for each required grant.
5. A required grant (`obligation: required`) without a seen use gives UNKNOWN when the member reads were not
   checked. A re-export can hide the only use, so its absence is not proven.
6. Code outside each definition belongs to its module. A module and a definition can share one full name in
   Python. The record names its module, so Model does not guess, and the table stays usable.
7. An access without a known target holds the rule when the grants of the component lead to a restricted member
   (#3221). The reason says what to do: write the type of the value, or review a call by hand. For Python, the
   classes of the value or the name of the member decide in both modes (AD-4112). A call without a member name
   keeps PASS in the contract mode `static_structure`. A module is no target of a call, so a
   function with the name of a module is one known target.
8. The text output states the number of undecided accesses and one place for each cause, in both modes.
   This is information. It changes no verdict. The JSON output has the same rows in `access_causes`.
9. One case stays silent: a language with symbols, but without member reads and without required written sites.
   Only TypeScript is such a language, and a test over all languages proves it. Rust without compiler facts
   gives UNKNOWN. The wrong results stay open in #3220 and in [known limits](../../known-limits.md).

A proven violation stays FAIL. A contract without a restricted member and without a required grant does not change.

**Rejected.**
- FAIL without a table: a missing fact is no violation.
- A second search for member reads in Eval: the collector owns the facts and Model owns their identity.
- UNKNOWN for each contract when the table is refused: a contract without a restricted member needs no table.

**Limits.** A value without a known type can come through a third component. Without a grant that leads to the
restricted member, its read gives no UNKNOWN.

**Tests.** `tests/test_cli_unread_members.py`, `src/engine/eval/tests/unit/requires_uses_tests.rs`,
`src/engine/model/tests/unit/symbol_sites_tests.rs`.
