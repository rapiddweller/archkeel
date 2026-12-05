# AD-2600: The Explorer keeps the recorded verdict

## Decision

The Explorer returns the verdict, exit code and rule rows that the scan recorded.
It never changes them when inputs change or premise data is missing.

The host compares the stored snapshot identity with the existing project fingerprint.
Both the source and contract digests must match for freshness to be `fresh`.
A mismatch is `stale`. If the identity cannot be compared, freshness is `unknown`.
The response tells the caller to run a new scan for a current verdict.
It names changed recorded inputs when their stored digests show the change.

## Why

Only eval decides a verdict. Freshness describes the evidence for that verdict.
A new source file can change a verdict even when all recorded files stay unchanged.

## Alternatives and limits

Do not replace a stale PASS with UNKNOWN: that creates a verdict outside eval.
Do not infer the names of new files from a digest. The snapshot does not store them.
For MCP, `--config` must name the configuration used by a non-default scan.

## Checks

`tests/test_explorer_verdict.py` checks stale PASS and CONDITIONAL PASS, legacy snapshots,
changed recorded files, the MCP response, and a new file under a scan root.
