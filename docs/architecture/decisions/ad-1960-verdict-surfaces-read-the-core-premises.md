# AD-1960: Verdict surfaces read the core premises

Status: proposed. Issue: [#2308](https://github.com/rapiddweller/archkeel/issues/2308).

The core frame owns the status and the premises of each rule. The shell projects one label,
status and list of approved premise IDs. CLI text and JSON use these values. The Explorer
snapshot stores the same values. Studio and MCP read them from the bounded snapshot queries.
An approved conditional verdict reads `PASS under premise P-…`.

Version 8 snapshots distinguish an empty premise list from missing premise data.
An older recorded PASS with missing data reads UNKNOWN and asks for a new scan.
The original status and any recorded IDs remain available for diagnosis.
The query does not change a recorded FAIL or a core decision.
If one verdict cannot fit in the existing answer limit, the query points to CLI JSON.

An UNKNOWN rule carries the actions that the core gives for its open windows. A changed
approval input thus shows the core's stale-entry action when the scan runs again.
If a checked snapshot input changes between scans, the query does not present an old
approval as current. It presents UNKNOWN and asks for a new scan.

Version 9 snapshots record the launch paths the core checked for browser approvals. A
record stores a digest or a required absence. A new file at an absent path, a deleted
input, or a changed digest makes the snapshot stale. A version 8 conditional PASS
without these records reads UNKNOWN until a new scan checks the approval.

Do not infer unconditional PASS from the absence of an ID. Older snapshots omitted that
field and did not keep every kind of premise. Do not format the label separately on each
surface. Those copies can disagree even when they read the same data.

The parity test scans a project with and without an approved window. It compares real CLI
output, the MCP tool and the Studio browser. The legacy test plants a bare PASS without
premise data and checks that the snapshot query does not assert it.
