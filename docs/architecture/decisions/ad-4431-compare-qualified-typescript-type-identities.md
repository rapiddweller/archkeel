# AD-4431: Compare qualified TypeScript types by compiler identity

## Decision

For `signature_conformity`, `shop.Order` names the type that component `shop` declares.
Eval uses `Model::related_declaration` to get its definition. It compares the definition ID
with the ID on the compiler's type shape. An external reference `sales:Order` instead
requires the compiler target `sales#Order`.

The same definition under an import alias matches. A different definition fails, even if
both types have the same fields. A missing or ambiguous binding gives UNKNOWN with its cause.
This applies inside collections, optional types and async returns.

## Reason and limits

Comparing only `Order` let a billing type satisfy a sales contract. Comparing the written
text rejects valid import aliases. Eval must not resolve imports a second time.
An unqualified `Order` keeps the short-name comparison. Matching an external reference
does not prove its definition outside the scan. The existing coverage hold still applies.

## Checks

`tests/test_cli_typescript_type_identity.py` checks local definitions, installed packages,
an alias, a generic parameter, merged declarations and a missing package.
`signature_shape_ts_tests.rs` checks the missing definition ID and an async return.
