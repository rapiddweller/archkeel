# AD-3439: Keep unbound callback coverage in affected rules

The owner confirmed AD-2616 for ArchKeel 5.0. Eval keeps UNKNOWN when a rule
needs the unresolved callback binding. The compiler's written trait binding
and any observed runtime window retain their separate meanings.

Direct dependency rules still use their source scope. A module cycle rule
needs evidence for its whole selected graph. AD-2550 external scope rules
read written external crate paths, which the missing callback does not supply.
A proved forbidden edge remains FAIL even when another binding is unresolved.

Do not turn a compiler instance, a trait name or a complete inventory into a
proof of the callback target. Do not invent a dependency to a candidate target.

The original generic callback fixtures, the actual Rust cycle and erased
dispatch fixtures, and the scoped Eval counterexample check the distinction.

AD-3631 amends the written cycle check for a measured local callback.
