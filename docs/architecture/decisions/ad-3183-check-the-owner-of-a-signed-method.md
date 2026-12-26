# AD-3183: Check the owner of a signed method

**Decision.** Check the binding before comparing a declared method signature. Match the method name and the resolved type identity. A proven re-export names the same type.

A binding to a method of a proven unrelated class fails. This needs complete scan coverage, complete base evidence in both directions, and a complete member inventory. A member such as `count = Other.count` can supply the method from another class. A non-method member, incomplete evidence, an inherited method, or a module function gives UNKNOWN. A proven missing definition still fails independently.

Contract identifies the declared method. Eval uses Model's existing symbol identities, resolved base edges, and coverage receipts. It does not resolve source names again.

The finding names both owners. A class assignment and an unread source file check that incomplete evidence gives UNKNOWN.

**Known limit.** A method binding without a signature is not checked. Leave unsigned bindings and their contract holds for a separate decision.
