# AD-2647: Refuse invalid configuration before system collection

A configuration rejection stops the request with exit 2 and no frame. A
system can find it during [preflight](ad-2622-preflight-system-contracts-and-publish-capability-limits.md),
before any part collects.

The configuration parser keeps a safe contract path when it rejects other
settings. The core validates that contract with the same bounded tree loader.
If the tree is invalid, the core reports the contract refusal. If it is valid,
the core reports the configuration refusal.

A part with an unavailable configuration file still gives an UNKNOWN frame.
There are no settings or contract path to check in that case. Treating a
rejected configuration the same way would let other parts start collection
in a request that the core already knows is invalid.

The system control in `scan_work_tests.rs` checks exit 2, no frame and zero
collector starts. It covers an unsupported later configuration with a valid
contract, an invalid root and an invalid mount.
