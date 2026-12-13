# AD-3926 A rebound `sys` changes the exact-site witness

**Status.** Accepted. Part of #2663 (Q20, Q21).

**Reason.** The witness of a `sys.modules.get("pandas")` site named the statement, the hazard
kind and the hazard name. It did not name the receiver. A `sys` that code rebinds (`sys = other`,
`def f(sys)`, a local `sys = o`, a star import) is not the standard module. Its site kept the digest
of a unique `import sys`, so an exact-site approval of the clean site still applied to it.

**Decision.** The survey marks a site when the name at the root of its chain is not one unique
plain import of the module scope, when the lexical scope that owns the name binds it by anything but
imports of one origin (a local `import other as sys`, a class-body `sys = other`), or when a
function or a lambda binds that name. The witness of
a marked site adds the constant `receiver_not_unique_import` to its operation, so its digest
differs. The witness of an unmarked site keeps its old shape and its old digest.

**Unchanged.** A clean `import sys` site keeps its digest, so existing approvals of it stay valid.
A function that only re-imports `sys` (`import sys` inside the function) binds the same module,
so its digest does not change.

**Limit.** The mark is conservative. A conditional or repeated `import sys` also changes the
digest, and a human must approve the site again. Binders that no scan of the module shows, such
as a write from another module, are not read.

**Rejected.** A new fact field for the receiver status. The digest already is the identity of the
approval, so one shape change in the operation text is enough.

**Checks.** `hazards_sys_witness_tests.rs` pins the whole witness (anchor and operation digest) of the clean site. It proves that a
module rebind, a repeated import, a conditional rebind, a star import, a `global` rebind, a
parameter, a keyword-only parameter, a local rebind and a lambda parameter each change it.
