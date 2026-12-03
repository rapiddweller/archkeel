# AD-3011 A block binding does not hide an outside global write

The TypeScript global-write reader keeps the declaration nodes it already finds. It checks known
block, function, parameter and `var` scopes before it attributes a write to a binding. A binding
pattern follows the same scope as its declaration.

Other declaration forms leave an affected write unresolved. A local name can refer to a global
object, so an unresolved global-object access remains visible. This change does not infer the
context of assembled fragments. A `with` statement can change the target of a write. Direct `eval`
can change bindings in its containing execution scope. The reader records writes in those scopes
as unresolved, not as exact global sites.

The reader checks `for...in` and `for...of` targets as writes. A target that it cannot bind,
including a destructuring target, stays unresolved. A script-level `var` iteration writes a global.
A local object binding does not prove that the object is local.

The producer tests cover unrelated blocks, nested functions, an enclosing binding, a parameter
and an explicit global write. The page-script reader uses the same global-write reader.
