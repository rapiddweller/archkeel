# AD-4141 A held site keeps its diagnosis

**Status.** Accepted. Part of #2612. [AD-4522](ad-4522-hold-python-module-dependencies-for-open-call-names.md) removes the class projection hold for Python.

**Reason.** One written site can hold two access rows. An example is
`ImportResolution.EXTERNAL`: the collector resolves the class reference, but it
cannot prove the member read. Eval holds the member read with the collector's
diagnosis. Eval also holds the covered class reference, because both rows share
the evidence ID. The second row kept only the receipt text, such as
"unresolved member reference cannot verify grant.uses". The cause was lost on
150 rows of the self-check and on 370 rows of DATAMIMIC CE `22a7604b`.

**Decision.** A site hold in `UsesAudit` stores the full reason of the held row,
with the collector's diagnosis. Each other row at that site gets the same reason.
A component hold keeps the receipt text only, because it applies to sites that
did not cause it. The verdicts, the rows and the evidence IDs do not change.
Report groups causes by the receipt text before the diagnosis, so the groups do
not change either.

**Rejected.** Release the covered row from the hold. The class reference does
not prove the member access, so a release can hide an ungranted member.
Resolve the member in the collector by its spelling. A written enum member does
not prove a stable runtime class (see the class projection hold).

**Limits.** The first hold at a site supplies the reason. The 46 import holds of
DATAMIMIC CE use another path (`requires_written.rs`) and keep their receipt
text. This record does not change the class projection hold.

**Checks.** `src/engine/eval/src/requires_held_site_tests.rs` checks a granted
read at a site with an unresolved read, with and without a diagnosis.
