# AD-3987: Compose project annotation evidence

## Decision

For #2648, use the resolved import records in the Python collector.
An absolute spelling alone cannot identify a relative facade. Add its
resolved route to the existing class index. Keep the checks for a sole
binding, class keywords, decorators, hooks and writes from AD-3954.

Use the AD-3986 reader on project aliases. Only a proven class or an
already proven value can supply a leaf. Each round reads the previous
round. Stop when no proof changes or at the class index limit. A cycle
without a proven definition cannot supply a leaf. Never use an alias as
evidence for a subscription hook.

An empty call to the visible builtin `frozenset` creates an immutable
default. A named enum default needs a resolved import and a literal
member of a verified enum with no methods. An attribute name alone
cannot prove that a descriptor is safe.

## Limits and checks

Do not infer a runtime definition from a separate declaration file.
Keep the hold for missing or changed bindings and for longer unresolved
chains. `project_annotation_tests.rs` checks cycles, a relative facade,
opaque operands, metaclasses, replacement and field defaults.

Alias assignment evaluates its right side immediately, even with future
annotations. Use the sole binding position before accepting a proof from
another round. An enum with `_ignore_` can remove names during construction.
Withhold that proof instead of simulating the enum namespace.
The project annotation tests reverse the binding order and remove a member.

A base must be bound before the class statement. For a project import,
require the provider's eager imports to be available first. A cycle or
a chain beyond the existing proof limit keeps the import unresolved.
A type-checking import does not initialize a runtime module.

Use the package prefixes from the module index. An eager submodule
import first runs the initializers of packages it enters. Include these
in the readiness check. A package that imports its own children has
already started. Check the target even when it shares that package.
For an enum default, accept only ordinary literal members. Special
bindings can remove a member or change its hashability.
