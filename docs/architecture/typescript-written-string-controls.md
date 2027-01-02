# Written string comparisons in TypeScript

The TypeScript profile refuses the rule kind `forbidden_construct`. For example,
select `string_literal_compare` and verify a TypeScript file that contains
`return s === "yes"`. Repeat with only `export const ok = true`. Both requests
return `outcome: refused` and `refusal_kind: unsupported`. Neither produces a
conformity verdict. The [collector](../../src/engine/collection/collectors/typescript/src/collect.rs)
initializes an empty constructs inventory. That field cannot prove absence.

The [older adapter notes](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/typescript-written-string-controls.md)
describe partial support in a previous implementation. Use the [rule catalog](../rules.md)
to check availability before writing a contract.
