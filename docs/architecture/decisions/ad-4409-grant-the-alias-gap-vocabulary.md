# AD-4409: Grant the alias gap vocabulary

**Status.** Owner decision. The architect confirmed the AliasGap/AliasOperand grants in the review of #2867, 17 December 2026.

**Cause.** [AD-2714](ad-2714-prove-python-alias-operands-after-indexing.md) keeps the cause of an unresolved alias operand.
The Python collector writes it. Model keeps it on the symbol entity. Eval names it in the access row and in the rule hold.

**Decision.** Add the closed vocabulary `AliasGap`, the operand record `AliasOperand` and the field `alias_gap` on `ValueData` and `SymbolEntity`.
Grant them as follows.

- Facts publishes the interface `alias-gap` (the type `AliasGap`) and adds `alias_gap` to `value-definition` and `value-model`.
- Python writes the four causes through `value-definition`. Model transports `AliasGap` without member rights.
- Eval requires `alias-gap` for `AliasGap.as_str` to publish the reason.
- Model adds `alias_gap` to `symbol-evidence.SymbolEntity`.
- Facts publishes `AliasOperand` and `ValueData.alias_operands` through `value-definition` for Python.
- Report transports the rows and reads `ValueData.alias` and `ValueData.alias_operands`.

**Why.** The cause is evidence. Model and Eval must not rebuild it from text.
Each grant is the smallest one that carries the value from its producer to its reader.
Report publishes the written expression and every operand, including its binding, status, position and cause.
Model needs only the first gap for the exact grant. The full list remains available to Explorer.

**Alternatives.** Reuse `Unproven`. It names a binding failure, not an operand of a written alias.
Carry the cause as free text. This breaks the rule against string-shaped types.
