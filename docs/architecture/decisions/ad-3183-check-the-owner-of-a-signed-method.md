# AD-3183: Check the owner of a signed method

**Decision.** Check the binding before comparing a declared method signature. Match the method name and the resolved type identity. A proven re-export names the same type.

A binding to a method of a proven unrelated class fails. The check needs complete base evidence in both directions. An inherited method, a module function, or an unproved owner gives UNKNOWN. A proven missing definition still fails independently.

Contract identifies the declared method. Eval uses Model's existing symbol identities, resolved base edges, and coverage receipts. It does not resolve source names again.

**Known limit.** A method binding without a signature is not checked. Leave unsigned bindings and their contract holds for a separate decision.
