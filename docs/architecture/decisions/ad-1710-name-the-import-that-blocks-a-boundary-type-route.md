# AD-1710 Name the import that blocks a boundary type route

**Status.** Proposed. First diagnostic change for #2088. It extends AD-550.

**Reason.** The model used the same `no_record` gap for an import it could not follow and a name
with no definition record. The two cases need different checks.

**Decision.** Keep the observed import with the route or the cause that blocks it. Name multiple
imports, import scope, an unproved source binding, or the hop limit. Cite the import sites when
available. If the walk finds neither an import nor a definition record, state what the scan lacks.
Give a remedy for each cause.

**Limit.** Keep the same route and symbol checks. No rule verdict changes. Existing facts do not
always say why the source binding is unproved. Use the existing fields and evidence IDs. A new
collector field or a guess about a decorator or writer would go beyond that evidence.

**Check.** `tests/test_cli_boundary_types.py` checks each cause. A plain re-export stays PASS.
Its twin with a conditional rebinding stays UNKNOWN and cites the import.
