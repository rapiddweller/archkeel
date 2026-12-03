# AD-2997: Keep historical verdicts separate from current verification

## Decision

The Explorer reads the stored verdict as history. It marks that answer as historical.
The `verify` operation uses the recorded exit code only when the snapshot is fresh.
When freshness is stale or unknown, `verify` returns exit code 2.
The stored verdict does not change.

The Explorer binds a call to a definition only when the collector supplies the definition ID.
Otherwise the call stays unresolved and retains its candidates.
Stories use only resolved call relations as proof.

## Reason

A past PASS does not verify changed inputs. A unique name does not prove a call target.
The Explorer presents evidence and does not create it.

## Alternatives and limits

Changing the stored verdict loses history. Returning its exit code as current verification can
accept stale inputs. Binding a unique name can claim a call without collector evidence.
Verification does not run a new scan. A stale or unknown snapshot requires a new scan.

## Checks

`tests/test_explorer_verdict.py` checks fresh, stale and unknown snapshot verification and
historical reading. `tests/test_explorer_queries.py` checks a unique candidate without an ID.
