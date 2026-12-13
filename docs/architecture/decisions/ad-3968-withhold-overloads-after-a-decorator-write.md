# AD-3968: Withhold overload evidence after a decorator write

**Status.** Proposed. Extends AD-2631.

**Cause.** A sole import of `typing as t` does not prove that `t.overload` still names the standard decorator.
An assignment or deletion can change the attribute without binding `t` again.

**Decision.** Use the Python binding walk to record writes to `overload` on a named receiver.
Withhold the decorator proof when the receiver names the imported `typing` module.
Keep the existing rule for a single implementation. Eval still decides the direct and facade grants.

**Alternatives and limits.** A project-wide veto for every attribute named `overload` rejects unrelated receivers.
The check uses written receivers. It does not infer arbitrary runtime aliases or execution order.

**Checks.** `test_overloaded_operation_import_uses_written_binding` covers replacement, deletion, module shadowing and an unrelated receiver.
The test also checks zero, one and two implementations, a later reassignment and missing grants.
