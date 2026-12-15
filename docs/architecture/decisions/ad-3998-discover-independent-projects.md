# AD-3998 Discover independent projects on first open

Extend AD-3997 for #2758. A single repository can contain several independent
projects. Choosing only the top manifest hides nested languages. Asking Studio
to infer a contract would conflate observation with architectural intent.

On plain Studio open, a container contract with no root scan and no TOML
now selects Discovery. Use --target for the declared view and --system for
system verification. A root scan still selects verification. An existing or
explicit TOML still owns its scope.

Core enumerates Git-visible manifest directories, skipping generated, test
and fixture trees. Reuse the standalone detector at each directory. The Rust
collector owns descendant manifests in its subtree. Keep distinct siblings.
Share one repository snapshot and publish scoped inventories and gaps.
Refuse ambiguous same-directory languages or duplicate selected files.
Never infer grants or publish a verification result from Discovery.

The nested Studio tests cover three languages, workspace membership, ignored
dependencies, overlapping TypeScript sources and an explicit override.
The optional TOML CLI tests distinguish Discovery, Target and Verification.
