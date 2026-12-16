# AD-4103: Grant a named provider interface

**Status.** Owner decision. Amends [AD-3405](ad-3405-contract-v6-grammar-reader-and-freeze.md).

**Reason.** A consumer that uses a whole interface must be able to name that interface once.
The provider owns the interface. An explicit grant of one operation must stay narrow.

**Decision.** `through` accepts both forms in one list: `["ownership", "topology.cycle_path"]`.
An interface selector includes each active operation that has an explicit binding. This includes
future authorized additions. An operation selector continues to select only the named operation.
`through` stays required, and `through: []` stays empty. Existing grants do not change automatically.

The Contract rejects unknown or duplicate selectors. A whole selector must reach an active bound
operation or a declared member grant. It rejects a whole interface and any explicit
operation in that interface in the same list. It also rejects selected operations with the same binding.
It expands selectors in list order and whole interfaces in provider declaration order. The existing grant
projection sends the resulting operation names, bindings and signature type bindings to Eval.

**Limit.** An interface name is not a module prefix or a wildcard. Selecting operations grants
no constant, field, alias or additional module. Planned or unbound operations do not enter a
whole-interface grant. [AD-4105](ad-4105-publish-member-grants-in-a-provider-interface.md) specifies
how an interface can also declare explicit member grants.

**Rejected.** Wildcards hide the provider boundary. Automatically replacing explicit selectors
changes their future meaning. Expanding selectors in Eval or Studio duplicates the Contract's work.

**Evidence.** Core contract operation tests check the declared document, projection order, the
signature type scope and refusal of invalid selectors. CLI fixtures run source that accesses an
active addition, an unselected operation and planned or unbound operations. The native pilot
changes only the `ownership` and `uml` selectors on Eval's grant from Model.
