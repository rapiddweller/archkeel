# AD-3627: Use compiler signatures for TypeScript navigation

**Status.** Proposed for 5.0.

[Code navigation](ad-3626-trace-code-changes-through-published-calls.md)
needs a source identity for a class factory, its exported alias and an
explicit constructor. Keep the TypeScript checker as the only resolver.
Use the selected signature and require one indexed implementation.
A direct, unannotated constant can refer to an identifier or a property.
A matching type alone gives no binding. Ignore type-only imports as values.

Collect the written sites while visiting declarations. Bind them after
the visit so that source order does not affect the result. A computed
method name runs in the enclosing scope. A parameter default belongs to
the callable. An instance initializer has no written caller in this model.

Report these links as static candidates. An assignment can replace a
factory at runtime. The signature cannot prove the executed body.
Do not add a second resolver for runtime values. Leave implicit
constructors, unowned expressions and unavailable signatures open.
Refuse the code index if the compiler cannot identify erased aliases.
Verification keeps its field inventory and does not use navigation
candidates for verdicts.

Check [compiler evidence](../../../src/native/typescript/provider/provider.test.cjs)
and [MCP candidate status](../../../tests/test_mcp_code_analysis.py).
