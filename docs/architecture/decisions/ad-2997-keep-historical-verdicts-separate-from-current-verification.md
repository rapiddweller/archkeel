# AD-2997: Keep historical verdicts separate from current verification

## Decision

The Explorer reads the stored verdict, its original exit code and its freshness as history.
It marks that answer as historical. A historical query can succeed without verifying the project.
The `verify` operation is separate from historical reading.
For a saved snapshot, `verify` always returns exit code 2 and directs the user to a new `validate`.
This also applies when the snapshot is fresh. The stored verdict does not change.

An existing verification cache hit can be reused when its required inputs and result integrity
are proven bound. This decision does not claim that Explorer snapshots provide such a cache.

The Explorer binds a call to a definition only when the collector supplies the definition ID.
Otherwise the call stays unresolved and retains its candidates.
Stories use only resolved call relations as proof.

## Reason

Explorer snapshot freshness does not establish the binding required for a verification cache hit.
A unique name does not prove a call target.
The Explorer presents evidence and does not create it.

## Alternatives and limits

Changing the stored verdict loses history. Returning its exit code as current verification
accepts an Explorer snapshot without the required binding. Binding a unique name can claim a call
without collector evidence. Saved-snapshot verification does not run a new scan.

## Checks

`tests/test_explorer_verdict.py` checks saved-snapshot refusal and historical reading.
`tests/test_explorer_queries.py` checks a unique candidate without an ID.
