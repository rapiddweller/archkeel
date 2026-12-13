# AD-3630: Isolate private TypeScript compiler evidence

**Status.** Proposed for 5.0.

Use the public compiler types in the provider. Keep checks for private
evidence in [one module](../../../src/native/typescript/provider/compiler.cjs).
A missing capability refuses the affected analysis. An absent resolver
field cannot prove an empty result. The checker can confirm a module
declared in the same file without a file lookup.

Keep the program's resolutions, cache, emit mode and transitive type-only
aliases. Resolving again or checking only the final symbol can give a
different answer. Use the compiler's package boundary for a declaration
in a nested installation. The former path expression named the outer package.

Reuse the project's parser settings for installed JavaScript. Determine
the package format for each file. The tests cover the pinned compiler.
Other project compiler versions can lack the required evidence.

Run `make typescript-compiler-check` for the public types and the
[resolution](../../../src/native/typescript/provider/imports.test.cjs) and
[refusal](../../../src/native/typescript/provider/provider.test.cjs) cases.
