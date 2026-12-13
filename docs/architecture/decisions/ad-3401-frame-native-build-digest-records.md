# AD-3401: Frame native build digest records

The native build digest uses a version marker and sorted file records. Each record has a
`file` marker, a NUL-terminated relative path, and the 32-byte SHA-256 of the file.
Feature bytes follow the records. Build scripts and `check_tree` use the same implementation.

The old framing allowed file bytes to contain another complete record. This was an ambiguity
before hashing, not a SHA-256 collision. The new digest changes for all builds. Rebuild the core
and collectors together. The digest identifies build inputs, not the complete binary or authority.
Paths that are not UTF-8 fail the build and the tree check. Lossy conversion can give different
paths the same identity.

Length-framed file bytes also resolve the ambiguity. Fixed-size file hashes avoid another length
encoding. The build-support tests check the ambiguous trees, stable results, path and order changes,
and the consumer check.
