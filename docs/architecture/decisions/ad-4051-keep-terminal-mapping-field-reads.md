# AD-4051 Keep terminal mapping field reads

**Status.** Superseded. The collector no longer resolves members itself. [AD-4522](ad-4522-hold-python-module-dependencies-for-open-call-names.md) replaces this check with Pyrefly targets.

**Reason.** A loop can read several fields of one mapped value (#2612).
The scope visitor treated a condition, comparison or formatted field as an escape.
This also hid independent violations on that value.

**Decision.** Reuse the terminal read check in the Python producer for these
expressions and both results of a conditional assignment. Use the same
mapping, annotation and write evidence as AD-3989. Eval checks each grant.

**Limit.** Passing the value itself, exposing its namespace or losing evidence
for the mapping type still stops resolution. A written type name cannot override
the library integrity check. Do not infer identity in Eval or Studio.

**Checks.** `tests/test_cli_python_mapping_access.py` compiles the consumer
and provider. It checks an allowed property, a denied sibling, a value that
escapes and an exposed namespace.
