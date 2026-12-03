# AD-3011 A block binding does not hide an outside global write

The TypeScript global-write reader keeps the declaration nodes it already finds. A direct `let`
or `const` declaration, including a binding pattern, in a statement block cannot bind a use outside
that block. The reader does
not use that declaration to suppress an outside global write.

Other declaration forms keep the existing conservative treatment. A local name can refer to a
global object, so an unresolved global-object access remains visible. This change does not add a
general lexical resolver or infer the context of assembled fragments. A `with` statement can change
the target of a write. Direct `eval` can change bindings in its containing execution scope. The
reader records writes in those scopes as unresolved, not as exact global sites.

The producer tests cover unrelated blocks, nested functions, an enclosing binding, a parameter
and an explicit global write. The page-script reader uses the same global-write reader.
