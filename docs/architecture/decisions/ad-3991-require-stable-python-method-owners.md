# AD-3991 Require stable Python method owners

The Python collector can see a method that a class namespace later removes.
It can also miss a method that code adds through a factory result (#2617).

Use the existing project class proof for the complete base chain.
Only the verified `abc.ABCMeta` form can discharge a class keyword.
Use the AD-3986 library checks for dataclasses and direct enum bases.
An exposed base cannot establish a stable subclass. An unresolved decorator
cannot establish a stable owner. Keep the written method for other queries.

Follow return origins when a caller exposes a factory result. A plain return
of an instance does not expose the class. Treat `locals()` and `vars()` as
live namespaces. A read alone does not establish a write.

Names can veto evidence across scopes. They cannot establish identity.
Indirect changes inside unscanned libraries remain outside this proof.
Eval alone decides whether the evidence is sufficient.

`scan_owner_tests.rs` checks the two counterexamples, verified and replaced
library objects, imported metaclasses, and plain classes with and without a method.
