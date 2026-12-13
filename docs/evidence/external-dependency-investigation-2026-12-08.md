# External dependency investigation: eval and model (2026-12-08)

Method: `git grep` of production code (before the first `#[cfg(test)]` of each file, no `_tests.rs`).
Rows for the external-dependency table of the register; authorization stays a human decision and no role string is touched.

| Dependency | Crate | Use sites in production | Result |
|---|---|---|---|
| serde_json | eval | none (`proof.rs`, `uml.rs`, `window_approval.rs` use it only in test modules) | investigated: already a `[dev-dependencies]` entry in `native/eval/Cargo.toml`; no production use. The register row "12 prod, eval dev" is right; no allowance for eval is needed |
| schemars | eval | `decide.rs:28` (`Conformity`), `run.rs:26` (`RunScope`), `window_approval.rs:16,33,47` (`WindowDecision`, `ApprovalRejection`, `RejectedApproval`) | investigated: derives `JsonSchema` for types that the frame publishes (report writes them, the frame schema is generated from them). The derive must sit on the type (orphan rule), so it cannot move without moving the type. Narrowest permission: eval, derive only, on frame-published types. Remove if those types move to report (not proposed) |
| serde_json | model | `gaps.rs:257` (digest of a site as JSON bytes), `symbols.rs:293` and `symbols/inventory.rs:42` (enum to and from its word) | investigated: three small uses, none a boundary. Proposed: keep for this candidate; the two word conversions belong to the enum owner (facts) as `FromStr`/`as_str`, and the digest is `facts::identity::stable_id` territory. Removal is not a one-line change |
| schemars | model | `gaps.rs:71,101,292` (`Window`, `WindowOrigin`, `WindowDiagnosis`), `measures.rs:15` (`Measures`) | investigated: derives for frame-published types, same as eval. Narrowest permission: model, derive only, on those four types |
