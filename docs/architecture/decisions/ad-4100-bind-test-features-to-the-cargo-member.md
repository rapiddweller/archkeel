# AD-4100: Bind test features to the Cargo member

Status: the owner approved the field and the exact Collect permission.

Collect reads `test-features` in `[package.metadata.archkeel]` from Cargo metadata.
Use the member directory as the key. A feature name alone cannot identify its owner.
Do not infer a test role from a spelling, a directory or a prefix.

Check the declaration against the member features and production targets.
Reject default activation, normal or build dependencies and production feature forwarding
that activate a test feature. Check the actual Cargo artifacts as well.
Missing or contradictory evidence must not hide a production dependency.

Collect passes the checked sets in `WorkspaceMembers.test_features` to the Rust collector.
The syntax walk excludes a condition only if every alternative needs a test build.
The code index keeps tests. Compiler receipts must identify the production feature matrix.

Ignore a dependency only when all its Cargo dependency kinds are development-only.
Use Cargo's resolved identities to detect a patch back to workspace code.
Do not inspect registry sources. Check local paths with production targets.
