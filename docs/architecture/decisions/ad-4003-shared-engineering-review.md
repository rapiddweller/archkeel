# AD-4003: Studio and agents read the same engineering review

Status: proposed with #2784. Amends AD-4002.

## Decision

The Studio-only guide made agents reconstruct question mappings and priorities.
Move the guide and the four ranked projections into the Explorer query service.
Expose one read operation through HTTP and MCP. Studio renders the result and
copies bounded tool calls for the selected snapshot, source page or pair.
Keep the existing source, findings, relationship and story operations.

Use the published Eval rows for findings and published Atlas measures for
import targets, declared interfaces and directed imports. A file with several
sites for one finding gets one entry for that finding. Such entries overlap
across files. This projection never changes the Eval totals or verdicts.
A combined score would discard the unit and imply an unsupported priority.

## Counterexamples and limits

Two UNKNOWN cycle checks and two passing checks can both yield zero files.
Return the matching status counts for both. Ambiguous paths cannot select
a unique module. Source excerpts require an indexed location and matching
digest. A new scan invalidates the previous handoff even at the same commit.
Keep local test excerpts and imported mutation data in the browser.

Exercise these cases in Explorer queries, FastMCP and Studio browser tests.
Verify ranking and source coordinates against one shared ArchKeel snapshot.

## Public boundary

The nine review modules added in #2777 have only same-component importers.
Directory nodes own these files. In contract 6 a `modules` entry publishes
a whole-module port. Keep the review implementation internal. Application
continues to call the existing Studio API module and Story screen.
