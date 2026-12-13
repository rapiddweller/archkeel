# AD-3500: Distinguish UNKNOWN from refusal

**Status.** Proposed.

## Decision

`validate` and `report` use one exit table: PASS and CONDITIONAL PASS exit 0,
FAIL exits 1, a refused command or failed delivery exits 2, and a completed
UNKNOWN exits 3. UNKNOWN is not a pass. A consumer chooses its own CI policy.
The release gate still requires zero FAIL and zero UNKNOWN rules.

The native core decides the verdict. The CLI maps the typed command outcome and
status to an exit. It checks that both published rule views name the same rules,
kinds and statuses. It does not evaluate the rules again.

## Compatibility

5.0 is a development line. Its documented UNKNOWN exit was 2; consumers that
check for exactly 2 must accept 3 as UNKNOWN. Both are nonzero. We found no
production consumer in this repository that requires UNKNOWN to be 2. A second
exit mode would add permanent CLI and test complexity without evidence of a
compatibility need. Release 4 remains unchanged.
