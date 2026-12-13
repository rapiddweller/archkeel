# AD-3027: Legacy reach counts do not identify operations

Status: accepted. Implements [D3 and D12](../native.md#owner-decisions).

Eval refuses any `trojan_horse_reach` record with a `count`, including `count: 1`.
The same count can describe different operations after a source edit. A refused record supplies
no declared load and does not narrow a gap. The producer's measured sites and limits stay visible.

Keep the field in the versioned contract reader and canonical bytes. Do not ignore the field or
read it as one: either change lets a retired selection apply to a site. Report the refusal through
`trojan_horse_reach.invalid` and name the migration path. Use a written dependency or leave the
window open. A verified independent approval in `window_patterns` needs one unique typed witness.

This decision keeps non-count legacy reach separate from window approval. Mounted contracts still
need the observed graph when non-count root declarations supply possible loads or narrow a gap.

The contract tests check the canonical round trip. Eval tests compare refused counts with the same
observations and no declaration. The CLI test checks the refusal and the migration text.
