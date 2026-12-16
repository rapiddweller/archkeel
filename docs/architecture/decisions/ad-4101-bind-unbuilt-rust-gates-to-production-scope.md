# AD-4101: Bind unbuilt Rust gates to production scope

Status: implemented.

AD-4100 checks test features by Cargo member. The Rust syntax walk uses that
scope, but the written inventory reported unbuilt gates under those features
as missing evidence. The result at `5b4683bc2` reported this at
`src/native/collect/src/repository.rs:273`.

The compiler receipt gives the repository-relative directory of its bound
Cargo member. The Rust producer checks the directory against the receipt's
workspace members. For an unbuilt gate, use the same test-condition rule as
the syntax walk. Each reporting member must have checked test features that
prove the gate requires a test build. Keep the existing release and debug
receipt checks. A partial written inventory cannot use the feature proof.

Keep the unresolved site when member evidence is absent or the condition can
hold in production. Keep observed written sites, including sites from shared
source. Do not infer the member from the source directory. Do not infer test
scope from a feature name or from a condition that Cargo did not build.
Use Cargo's member evidence and the existing Rust condition parser.

The `scoped_nodes` macro belongs to the Rust scope code. The Collect feature
checks take the feature data they need and import external types directly.
These changes remove the two reverse dependencies and the indirect
`serde_json` import.

`test_written_sites_count_only_production_uses` exercises the debug and
release receipts with real Cargo builds. It checks a test-only item, a
test-only statement and an unbuilt gate with a possible production branch.
`an_unbuilt_gate_needs_matching_member_proof_in_each_receipt` checks absent
and different members, negation, `cfg_attr` and unreadable text.
`a_receipt_member_must_be_in_the_checked_workspace` checks the receipt binding.
