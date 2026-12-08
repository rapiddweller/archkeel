# R-authoring

A small Cargo workspace for the authoring workflow of Studio. It has no ArchKeel contract and no
scan configuration: `archkeel init` drafts them. Two crates: `base` publishes `make`, a typed
operation; `app` calls it. Remove the dependency of `app` on `base` from the contract and the
`REQUIRES` rule fails with the import as evidence. Add it again and the run passes.
