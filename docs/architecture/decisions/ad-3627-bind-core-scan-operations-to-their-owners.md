# AD-3627 Bind Core scan operations to their owners

Core passed functions for fixed operations. The compiler could not
establish the target at 30 sites. A function pointer or a blanket
exception would still leave the target unproved.

Collect owns the monotonic phase clock. Core uses only `monotonic`,
`now` and `elapsed`. Tests can step time. A scan without timings does
not read the phase clock. Process deadlines remain separate.

Core reads the language catalog from Capability. The progress thread
can fail to start without stopping the request. The scan verifies
the linked reply after ingestion. The harness keeps separate checks
for supplied replies and the baseline. Each part uses the same graph
derivation, including the diagnostic for a refused join.

Review policy selects which evidence to request. An explicit pull request
needs no discovery. An exact match needs no ancestry proof when the
policy accepts it directly. Missing required evidence grants nothing.
Tests supply GitHub responses to the same authorization path.

The timing, rule catalog, heartbeat, trust, engine, baseline and GitHub
review tests cover these boundaries. This does not resolve other generic
calls or change how Eval decides a rule.
