# AD-1711 Module initialization needs positive evidence

**Status.** Proposed (#2278).

**Reason.** The Python survey used an empty hazard list to complete three proofs. An unlisted operation can change a class member, a standard provider, or the class inventory while a module loads.

**Decision.** Require a closed form for module initialization before using these three proofs:

- The standard `Protocol` exemption for `placeholder_body` and the canonical provider for `protocol_declarations`.
- The exact method target of a call on a fresh instance for `call_owner`.
- The empty class inventory for `symbol_placement`.

An unsupported initialization has an unrestricted effect on these proofs. Keep the written facts that do not need them. The positive form checks function headers, class headers and class bodies. It accepts calls only for the bounded standard dataclass decorator. It also checks the origins of the standard names that it uses.

**Rejected.** Adding operation names to the hazard detector misses the next unlisted operation. A scan-wide gap for every unsupported initializer also holds rules that do not read these proofs.

**Limit.** This decision does not model arbitrary function bodies or change the import scope. An opaque operation that happens to do nothing still holds the three proofs. Other readers of class identity, including lazy export routes, need their own checks.

**Checked by.** `tests/test_collector_false_pass_python_initialization.py` runs four trigger forms in CPython and the release core. It checks each changed effect, each opaque benign twin, and a closed control for each proof.
