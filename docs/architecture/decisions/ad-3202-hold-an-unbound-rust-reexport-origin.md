# AD-3202: Hold an unbound Rust re-export origin

Status: accepted.

The compiler can report a re-export origin whose module the Rust producer cannot
join to a scanned module. The producer must report the site as an unresolved
module binding. It must not discard the origin and report a bound entry.

This applies AD-2260 rule 12. Missing binding evidence cannot prove that a
target-symbol rule passes. The existing unresolved-site coverage holds the affected
rule. The test `missing_origin_module_does_not_become_a_bound_entry` checks the join.
