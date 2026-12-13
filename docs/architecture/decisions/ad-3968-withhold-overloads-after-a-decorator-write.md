# AD-3968: Withhold overload evidence after a decorator write

**Status.** Proposed. Extends AD-2631.

**Cause.** A sole import of `typing as t` does not prove that `t.overload` still names the standard decorator.
An assignment or deletion can change the attribute without binding `t` again.

**Decision.** Use the existing module-use walk to resolve the receiver in its lexical scope.
Withhold the decorator proof in a module that writes to `overload` on the imported `typing` module.
An attribute annotation without a value reads its receiver but does not write the attribute.
Keep negative evidence for a lone declaration. A decorator write cannot supply a missing implementation.
Keep the existing rule for a single implementation. Eval still decides the direct and facade grants.

**Alternatives and limits.** A project-wide veto for every attribute named `overload` rejects unrelated receivers.
The check uses written receivers. It does not infer arbitrary runtime aliases or execution order.

**Checks.** `test_overloaded_operation_import_uses_written_binding` covers replacement, deletion, module shadowing and an unrelated receiver.
The test also checks local and global receivers, zero, one and two implementations, a later reassignment and missing grants.
