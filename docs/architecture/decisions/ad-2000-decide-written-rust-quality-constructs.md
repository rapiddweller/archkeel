# AD-2000: Decide written Rust quality constructs

**Decision.** Rust uses `forbidden_construct` with the same source and allowance fields as
Python and TypeScript. Syntax proves `rust_unsafe`, `rust_allow`, `rust_expect`, `rust_as_cast`,
`rust_panic`, and `rust_unwrap`. The last two describe the written invocation and method name.
Lint facts cite the name in each attribute. Code under a feature condition is still written code.
Test code follows the scan configuration. The collector does not count code outside the scope.
Raw identifiers match the same names. `rust_unsafe` also counts the keyword in unsafe attributes,
foreign items, and function pointer types. If the parser supplies opaque tokens for a source form,
that form cannot prove absence.

With `rust_type_reach`, the compiler supplies the operand type before adjustments and the
result type of each cast. A raw pointer, function pointer, or function item on either side
gives `rust_pointer_cast`. An integer or float on both sides gives `rust_numeric_cast`.
All other casts give `rust_other_cast`, including an enum discriminant cast.
The compiler also resolves standard
`rust_transmute`, `rust_box_dyn_any`, and `rust_downcast` sites. A proof must match the file,
span, and form of the written site in the verified source. An unrecorded expansion is a window.
An expansion's tokens alone do not prove a violation.

**Rejected.** Guess a cast from its target or identify a standard function by its spelling.
Neither proves the source type or the function identity.

**Limit.** Compiler-dependent coverage is partial. The observed build matrix does not prove
absence in every configuration. A proved site can fail the rule. Missing evidence keeps it
UNKNOWN. Construct rules select modules; more specific source scopes do not give an absence proof.
The Rust driver does not publish a complete expansion inventory.

**Checked by.** `tests/test_cli_native_rust_constructs.py` runs the Rust compiler and probes
macros, feature gates, module lints, enum casts, test scope, and dependencies outside the roots.
