# AD-3435: Preserve coverage gaps with written door evidence

**Decision.** Eval applies explicit gap effects to the rules that read the
affected evidence even when a profile supplies a compiler written-door
inventory. The inventory still supplies the written-door evidence defined
in AD-2406. An unbounded collection gap still holds the rules that need the
profile. The inventory does not say which unmeasured sites it covers.

**Reason.** A compiler inventory can exist while a particular module or
operation remains unmeasured. Discarding every gap effect in that profile
can give a PASS without the evidence the rule needs.

**Limit.** Explicit effects still restrict which rules a gap holds. This
decision does not change the separate handling of pair gaps.

**Check.** `written_inventory_does_not_erase_a_scoped_gap` checks that the
door rules remain UNKNOWN and the independent assignment rule remains PASS.
The `include!` integration fixture checks that an unbounded gap cannot yield
PASS. The real Rust cycle fixture checks that an observed violation still
yields FAIL.
