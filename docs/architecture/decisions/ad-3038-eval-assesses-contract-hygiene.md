# AD-3038: Eval assesses contract hygiene

Status: accepted. Updates [AD-466](ad-466-the-core-checks-contract-hygiene-and-binds-each-provenance-file.md) ownership.

Model supplies component crossings and the owners of pair ends.
Eval assesses component pairs, marked graph drift, contract references, declarations, and interface lifecycle.
Pair assessment uses the same whole-package selector as `forbidden_dependency`.

Core reads provenance bytes and publishes the findings. It retains the existing finding IDs, stable keys, and text.
Use one Eval entry point for hygiene. Remove the Core ports for pair classification and standalone interface lifecycle.
Add no dependency grant.

Check root and mount hygiene against the same inputs on both Core builds.
