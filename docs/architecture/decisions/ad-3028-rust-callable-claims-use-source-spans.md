# AD-3028: Rust callable claims use source spans

Status: accepted. The owner selects a new Facts protocol under [D5](../native.md#d5) and
[AD-345](ad-345-collector-facts-have-one-typed-definition-in-archkeel-facts.md). Facts 11 stays byte for byte.

## Decision

Collectors write Facts 13 from the common typed records. Older external replies can still use Facts 11.
Readers of new replies must accept Facts 13. Request versions and the Python resolver request stay the same.
Python writes the new version without Rust callable evidence.

Version 12 remains the read format for old archives. Store writes version 14 for archives of the new records.
The archive uses its own envelope version because only archives can carry saved-only scope and inventory statements.
Store rejects the new fields under versions 11 and 12. It does not grant archives linked authority.
Generate the Facts 13 and Frame schemas. Do not publish a schema file for the archive envelopes.

The Rust collector records declaration text from the same `syn` syntax walk that reads each function or method.
Each complete signature cites its whole span and the text between its parameter parentheses.
Each parameter cites its position and, if written, its type tokens.
An explicit return type cites its type tokens. A shorthand receiver has a position and no type annotation.
These fields describe declarations. They do not state compiler-resolved types.

The Rust collector checks these claims through the profile hook in
[AD-688](ad-688-a-reply-states-its-validation-table-and-the-store-keeps-a-language-free-minimum.md).
The check binds each excerpt to its position and refuses unmatched text, missing parameters and duplicate names.
The same hook checks direct-call witnesses for functions and methods.
A method witness must keep the caller and target on the same nominal type.
Each direct target cites the written operation at that call site.
The operation distinguishes a function path from an inherent method on written `self`.
The witness records the measured crate target root so the check can bind `crate::` paths.
The operation citation binds the call ID, declaration ID, root, and proof kind.
Written text without this binding cannot supply a direct target.
The live Rust check reads the file again through the snapshot reader and checks its recorded input digest.
It matches the captured source line to that file and the callee bytes to their column on that line.
The check uses the same Rust call walk to confirm that the position holds a call in the syntax tree.
A reply without the checked snapshot can carry an observation, but Explorer does not publish it as a verified target.
The Store checks references and ranges. Its legacy import-bound witness check stays in place.
The Frame carries the checked facts to Shared Query.

## Limits

The collector marks a signature incomplete if its positions do not bind uniquely.
This includes signatures over 4,096 bytes and comments or literals that prevent a safe check.
An incomplete signature has no position claims.
Calls with no direct source proof remain unresolved.
A call through a renamed import (`use x::f as g; g()`) is resolved but not linked.
The witness requires the written callee name to equal the declaration name.
A later decision may bind the call through the written alias.
Calls stay unlinked when the callee does not fit on one bounded source line.
Comments or literals elsewhere on that line do not prevent a link.

## Alternatives

A second parser or resolver would give the check a second interpretation of the source.
A substring check would let a type from a different position support the claim.
Neither establishes the link from the measured position to the published type.

## Checks

The collection tests pass changed facts through the profile hook.
They cover swapped, missing and added positions, opaque tokens, lifetimes and receiver forms.
They refuse coherent wrong targets, including a claim for a call on `other` as if it were on `self`.
They check the old read versions, the new archive round trip and rejection of the new fields under old versions.
The Shared Query test checks that the SQLite projection keeps the declared signature.
