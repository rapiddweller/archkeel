# AD-4059 Use FACTS identities for script effects

**Reason.** Store duplicated the separator, digest and prefix format of
`stable_id` when it checked a script effect and its gap.

**Architect decision.** Replace Store's `public.sha256_hex` grant with
`public.stable_id`. Grant `Part.Text` and `Part.Number` for these checks.

**Decision.** Store supplies the module, line and column of the evidence.
It supplies the effect ID for the gap. FACTS encodes the parts and produces
both IDs. Store still rejects a mismatched effect, location or gap.

**Checks.** Compare both IDs with the previous format for text and integer
parts. Include non-ASCII names and changes to either coordinate. Run the
Store admission tests and the self-check.
