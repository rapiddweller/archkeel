# AD-3918: Read Python type positions and separate metadata

## Reason

The Python survey left a gap for a class even when it had the declaration and its import.
It missed the values of explicit type aliases and the bounds and defaults of type parameters.
It also read strings in `Annotated` metadata as code (#2648, #2023).

## Decision

Keep the written inventory of AD-2370. Use the existing declaration index and import bindings
to identify classes. A decorator can replace a class. Require an undecorated class or a proven
standard `dataclass` decorator. Check type parameter names in their declaration range.
Read an explicit alias value at its definition. Reuse a local alias only after the survey
has read its value without a gap or an `Any` site.

Use the bounded Ruff parser for quoted types. In `Annotated`, read the first argument as
a type. Visit metadata expressions for runtime effects, but do not evaluate metadata strings.
Keep `Literal` values separate from types. Count `object` in the untyped signature measure.
Only a proven `Any` produces an `any_annotation` signal.

## Alternatives and limits

Reading every string as code invents imports. Accepting every imported name as a class
hides re-exported `Any`. Computed types, unresolved bindings, unchecked alias chains,
type comments and unread forward references keep a gap. The collector does not execute Python.
Eval owns the verdict.

## Checks

`constructs_aliases_tests.rs` checks owners, alias values, type parameters, rebindings,
class decorators and computed expressions. `hazards_importers_tests.rs` distinguishes metadata
from executable expressions. `typing_count_tests.rs` checks nested `object` and `Any`.
