# AD-1990: Key compiler facts refusals by cause and site

**Decision.** The core sends a typed refusal on the private compiler facts channel.
The Rust collector hashes the refusal cause, the compiler facts subject and the site, when known.
A site names a Cargo configuration or the field that failed to bind. Diagnostic text stays in
the title. The coverage gap stays UNKNOWN and keeps the other compiler gaps.

A baseline reads the same typed cause and subject. A wording change leaves their key unchanged.
The first run with this change produces a new ID for an affected gap. An old baseline needs an
explicit refresh. A compiler facts refusal is missing input and cannot be closed by a window
approval. The collector does not translate any old ID into an approval.

**Rejected.** Hash the display text or split English sentences to infer the cause.
Also rejected: use one ID for every compiler facts refusal. Different failed configurations
and refusal causes remain distinct.

**Limit.** The old private descriptor carries only text. It retains the text for display and
has a separate untyped-refusal cause. This decision does not change IDs of unrelated gaps.

**Checked by.** `collect::reach_tests` compares all gap IDs after a pure wording change.
`gap_key::tests` compares baseline keys and checks a different cause and site.
