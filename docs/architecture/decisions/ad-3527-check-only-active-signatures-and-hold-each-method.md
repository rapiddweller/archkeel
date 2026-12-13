# AD-3527: Check active signatures and keep each method's evidence separate

**Scope.** Implementation of AD-3405, issue #2617. All four obligations remain.
The grammar and the owner's rule selections stay unchanged.

**Decision.** A planned component cannot publish a module port (SM17).
Its items inherit the planned state for conformity, as the public surface already does.
Do not require an implementation of a planned operation, method or type.
The document keeps the declaration. Its unverified signatures stay on hold.
An unbound planned item and a grant lifecycle still require S6 evidence.
This check concerns one revision. It cannot prove a transition across revisions.

The existing rule `signature_conformity` compares active constant annotations, record fields,
variants and explicit signatures, including methods. It compares written annotations only.
A method hold now names `Type.method`. A signature on another method cannot discharge it.
An absent method is a mismatch only if the inventory proves absence.
A missing binding or partial Python inventory keeps the affected comparison unknown.
A measured mismatch still fails. An unverified declaration stays visible even when the rule is absent.
A coverage gap alone cannot identify whether the rule is absent or only covers part of the declaration.

**Rejected.** Do not enable a rule on behalf of the contract owner. Do not infer a method binding from a name.
Do not add another checker. Contract already projects declarations. Model relates symbols. Eval compares the pairs.
No generic algorithm or dependency changes.

**Tests.** Marker-6 declaration tests cover the planned module refusal and the active projection.
Core hygiene tests combine signed and unsigned methods. Native Python scans exercise a planned type,
a constant mismatch, a changed return, an absent method and an unbound method.
Eval tests contrast complete and partial method inventories.

## Planned grants and operations

A planned binding was both public and planned. A consumer could use it before implementation.
Keep the planned declaration in the document and its lifecycle on hold, including inherited lifecycle.
Only active grants between active components can authorize a dependency. A planned operation
adds no active selector. A planned method adds no member permission or transitive type binding.
A written import without another active grant fails even if the operation has no definition.
The contract read returns the proposal in its documents. The projected requirements describe active permissions.

The native import test compares a built grant with a planned operation and a planned grant.
The mixed declaration test keeps an active sibling. The Explorer test preserves the unobserved declaration
and the native denial together. Receipt tests use planned items, because SM17 forbids a planned module port.

A signature can return a type without granting its planned methods. Publish each explicit planned
method binding on the existing planned surface. Eval checks that surface even when the grant has
no member list. A bound planned method fails. Its active sibling remains available.
