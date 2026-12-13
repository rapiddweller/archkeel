# AD-2636: Keep the type alias kind at the written port

**Status.** Proposed for #2636, #2637 and #2638. Extends AD-3524.

**Cause.** The Python declaration reader rejected `|` and every ellipsis.
The facade record also lost the alias kind of its imported name.
Eval requires this kind at the exact port.

**Decision.** Read unions from the existing Ruff syntax tree.
Accept an ellipsis in the second position of a homogeneous tuple or the first position of a callable.
Require the builtin tuple or a sole standard import for these forms.
An ellipsis alone and a nested call do not supply alias evidence.

Use the existing Python import index to classify an explicit re-export.
Keep the facade name and its evidence. Copy only the kind from the explicit alias declaration.
Do not grant the defining module, a sibling or a member.
Eval reports when the collector cannot prove a unique binding or origin.

**Limits.** The written name does not prove a valid type, a signature or runtime dispatch.
Following a name by spelling can hide a missing definition. A second resolver in Eval can disagree with the collector.

**Checks.** `explicit_alias_import_requires_one_origin_and_the_exact_grant` compares direct and facade imports.
It checks ambiguous, missing and replaced origins, computed expressions, invalid ellipsis positions and ungranted uses.
