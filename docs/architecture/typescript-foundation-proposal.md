# TypeScript provider

The [collector contract](../../src/engine/collection/collectors/typescript/.archkeel.json)
defines ownership. The [manifest](../../src/engine/collection/collectors/typescript/Cargo.toml)
pins the `tsrs` crates. Follow [compiler program creation](../../src/engine/collection/collectors/typescript/src/compiler.rs)
and [reply construction](../../src/engine/collection/collectors/typescript/src/collect.rs).
Use these paths for a provider probe before adding language logic.

## Evidence and limits

Check the [profile limits](../known-limits.md#typescript-profile) and the [rule catalog](../rules.md).
The [earlier adapter proposal](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/typescript-foundation-proposal.md)
describes the removed Python implementation. Its architecture and capability claims
do not establish what the Rust collector supports.
