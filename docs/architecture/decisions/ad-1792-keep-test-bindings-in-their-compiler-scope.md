# AD-1792: Keep test bindings in their compiler scope

**Status.** Accepted. This amends AD-1790.

**Decision.** Preserve test provenance when the producer compacts compiler facts of one
configuration. An exact product join uses the product files of the verified binary target. If a
scan excludes test sources, an unbound module that has only test facts does not make product
reach incomplete. An unbound module with any product fact retains the affected pair.

**Reason.** Rust can add modules to a binary under `cfg(test)`. The product syntax index has no
owner for those modules. The absence says nothing about the completeness of the product facts.

**Rejected.** Do not allow test bindings to fill a missing product binding. Do not discard test
facts that add possible reach to a bound module.

**Limit.** Each feature configuration reads only its verified Cargo units. An absent or incorrect
test flag does not prove test ownership. A scan that includes test sources keeps the
incomplete-facts check for the combined scope. The exact join still controls selected edges.

**Checked by.** The compiled test-only module cannot hold an otherwise excluded product pair.
An unbound generated product body retains the pair. A real cycle in a binary with the same
name as its library still fails.
