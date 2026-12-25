# AD-4432: Compare qualified TypeScript types by compiler identity

## Decision

For `signature_conformity`, `shop.Order` names the type that component `shop` declares.
Eval uses `Model::related_declaration` to get its observed `SymbolEntity`. Eval calls
`SymbolEntity::has_fact_id` with the opaque `FactId` on the compiler's type shape. Eval
never reads `FactId.as_str` or `Entity.id` for this comparison. An external reference
`sales:Order` instead requires the compiler target `sales#Order`.

The same definition under an import alias matches. A different definition fails, even if
both types have the same fields. A missing or ambiguous binding gives UNKNOWN with its cause.
This applies inside collections, optional types and async returns.

## Reason and limits

Comparing only `Order` let a billing type satisfy a sales contract. Comparing the written
text rejects valid import aliases. Eval must not resolve imports a second time, and Model
keeps ownership of `FactId.as_str` and entity IDs.
An unqualified `Order` keeps the short-name comparison. Matching an external reference
does not prove its definition outside the scan. The existing coverage hold still applies.

## Rust: the last name proves nothing (#3152)

For Rust, Eval compared only the last path segment of a written type with the declared name. A signature that used
`other::Order` got PASS for a declared `model::Order`. A named type in a Rust signature is now UNKNOWN, as in Python.
A written builtin form against a declared name is still FAIL.

This also ends the PASS for the right type, with and without compiler facts. The compiler states the definition of a
parameter and of a return type, so Eval can prove it later. That needs the owning component and the shape of each type
argument in the comparison, which is about 125 lines. Rejected for now because of its size.
Fields, constants and tuple elements have no compiler shape, so they stay UNKNOWN in both designs.

## Checks

`tests/test_cli_native_rust_named_type.py` checks the Rust cases: another module, a renamed `use`, a glob, `self::`, a
nested module, a type alias and a list.

`tests/test_cli_typescript_type_identity.py` checks local definitions, installed packages,
an alias, a generic parameter, merged declarations and a missing package.
`signature_shape_ts_tests.rs` checks `has_fact_id` matches, mismatches, missing definition
IDs and async returns.
`signature_relation_tests.rs` checks `Entity::has_fact_id` for defined, undefined and empty IDs.
