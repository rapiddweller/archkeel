# AD-2570: Compiled targets can use a package's public names

The compiler receipt records the Cargo target kind. A binary or build script
can use another target's public name inside the same component (AD-622).
The collector checks the target boundary after it binds both modules. A use
within one target still needs to cross a component boundary.

The test receipt keeps its test role through the merge. The checked written
inventory still excludes test uses, so test-only use does not satisfy
`unused_public`.

The compiled tests cover a same-package binary, a build script in the same
component, and a test-only caller.
