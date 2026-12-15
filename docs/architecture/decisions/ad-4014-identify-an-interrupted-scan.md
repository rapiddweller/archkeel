# AD-4014: Identify an interrupted scan

Status: proposed for #2767.

The frame reader reports the scan mode and the signal for a negative process
status. Discovery also reports the requested root. Reject partial output.
A signal gives no evidence of memory exhaustion or the last active collector.
Do not report either as the cause. A project refusal still has its own diagnostic.

`test_interrupted_discovery_identifies_the_scan_without_claiming_a_cause`
checks interrupted and empty responses.
