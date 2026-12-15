# AD-4086 Compare the fields of plain variants

The contract defines a plain enumeration value as a variant with no
fields. A carrying variant requires at least one field. The contract
does not select a Rust constructor syntax.

Eval compares the field count after it checks inventory completeness.
Keep the original annotation for consumers. Empty braces or parentheses
carry no fields. The tuple `Done(())` carries one field of type unit.

`test_plain_variants_require_zero_measured_fields` checks all three
empty forms, a named field, a unit field and a conditional field.
