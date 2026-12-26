# AD-4555 Hold `complete_requires` when the member reads were not checked

**Status.** Proposed. Fixes #3219. It extends AD-512 and AD-4114.

**Problem.** A contract can restrict the members of a type. Other components can then hold a value, but must not
read the restricted members. ArchKeel finds a read in the symbol table: the list of definitions and their uses.
When the table was missing or refused, only a grant with `uses` gave UNKNOWN. All other restrictions were
skipped without a word, so a forbidden read gave PASS.

**Decision.**
1. A profile (the code of one language) without checked member reads holds `complete_requires` as UNKNOWN when
   the contract restricts a member. The restrictions are: a grant with `uses`, an `opaque` type, a record with
   `projection`, a planned method, and a type that only the signature of a granted operation names.
2. The reader needs no grant to the owner, because a value can reach it through a third component.
3. The contract asks for the table in each of these cases, not only for `uses` and `opaque`.
4. A grant with `obligation: required` and no observed use gives UNKNOWN when the member reads were not
   checked. A re-export can hide the only use, so its absence is not proven.
5. A proven violation stays FAIL. A contract without a restricted member and without a required grant does not change.
6. The reason names the language and the cause that Model states. The next step is a review by hand.
7. TypeScript is the one exception, with one name in the code: `RESTRICTED_READS_NOT_CHECKED`. Its collector
   records no member read. The wrong PASS stays open in #3220 and in [known limits](../../known-limits.md).

**Rejected.**
- FAIL without a table: a missing fact is no violation.
- A second search for member reads in Eval: the collector owns the facts and Model owns their identity.
- UNKNOWN for each contract when the table is refused: a contract without a restricted member needs no table.

**Limits.**
- Model refuses the whole Python table when a module and a definition share one full name and a file reads an
  attribute outside a function. The reason does not name the two definitions.
- A parameter without an annotation has no known type. A read through it is not found, also with a good table.

**Tests.** `tests/test_cli_unread_members.py`, `src/engine/eval/tests/unit/requires_uses_tests.rs`.
