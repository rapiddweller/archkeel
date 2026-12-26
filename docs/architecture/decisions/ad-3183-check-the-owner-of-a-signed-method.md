# AD-3183: Check the owner of a signed method

**Decision.** Check the binding before comparing a declared method signature. Match the method name and the resolved type identity. A proven re-export names the same type.

A binding to a method of a proven unrelated class fails. This needs complete scan coverage and complete base evidence in both directions. One own definition with a proven stable binding is enough for the named method. If the class has no own member of that name, the check needs complete method and attribute inventories.

Model records the collector's proof that the class owner is stable and checks that its base edges resolve. Without that proof or a complete member inventory, the scan cannot rule out an unreported base.

A member such as `count = Other.count` can supply the method from another class. A non-method member, incomplete evidence, an inherited method, or a module function gives UNKNOWN. A proven missing definition still fails independently.

Contract identifies the declared method. Eval uses Model's existing symbol identities, resolved base edges, and coverage receipts. It does not resolve source names again.

The finding names both owners. Tests cover a class assignment, a decorator that replaces the class, and an unread source file.

**Known limit.** A method binding without a signature is not checked. Leave unsigned bindings and their contract holds for a separate decision.
