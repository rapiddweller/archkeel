# AD-4090 Keep only observed Rust pair gap data

The three Rust callers supply a reason, evidence, a source and a target.
None supplies dispatch flags or additional calls. None needs a slot number.
Keep the compact records and release the duplicate index before expansion
to limit memory use on large projects (#1942).

FACTS defines the record identity from the reason, evidence and source.
The target belongs to the payload. It can be unknown.
`compact_gaps_keep_distinct_sites_and_the_source_as_subject` compares
both target cases with the complete records from FACTS.
