# AD-3434: Bind access decisions to the observed site

**Decision.** Explorer associates an Eval decision with an observed access by
fact ID within the source and target component pair. A decision without a
fact ID can show covered access only when the evidence ID, component pair
and binding all match. An undecided decision can carry uncertainty at the
evidence location.

**Reason.** The same binding can occur at different sites. One import
statement can also give different bindings the same evidence ID. A match
using either value alone can mark another access as covered.

**Limit.** When no matching proof is available, a cross-component access
remains undecided. Explorer uses Eval's decision and does not check the grant.

**Check.** `test_access_conformance_cannot_move_between_sites_with_the_same_binding`
checks both collisions and the matching cases.
