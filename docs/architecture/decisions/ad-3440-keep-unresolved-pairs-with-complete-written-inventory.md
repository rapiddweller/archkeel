# AD-3440: Keep unresolved pairs with complete written inventory

**Status.** Proposed with the change.

**Decision.** A complete written inventory does not discharge an unresolved
pair. The collector may withhold a gap when it proves that specific site.
An empty target can name any module. For a directional rule, a measured source
with one owner holds the rule only when its source selector includes that
module. An unmeasured or unowned source keeps the conservative hold. A global
external rule still reads an unread expansion.

**Reason.** An outside macro can rebind a receiver even when the inventory is
complete. Suppressing its gap gave a forbidden dependency rule a false PASS.

**Alternatives.** Suppressing all empty targets treats completeness as proof of
each expansion. Holding every source loses independent decisions. Neither is
supported by the evidence.

**Limit.** This does not resolve a macro or invent an edge. A known violation
still fails. It does not change window or dispatch evidence.

**Checks.** `test_unread_macro_scope` checks a related UNKNOWN, an unrelated
PASS and a known FAIL in one Rust scan. The Eval controls compare an unread
derive with the same model without that gap. The real derive fixture checks a
known derive remains decidable.
