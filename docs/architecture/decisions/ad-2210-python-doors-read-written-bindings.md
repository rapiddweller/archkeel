# AD-2210: Python doors read written bindings

This decision amends [AD-504](ad-504-the-python-survey-writes-the-publication-route-of-each-named-import.md).

## Decision

The linked Python collector records the written import binding separately from its re-export
route. The interface rule checks the provider at the written entry. An exact `module:name` grants
that entry. When the contract publishes a whole module, a literal `__all__` names its grants.
An absent `__all__` grants no named entry. An unread `__all__` holds a check that depends on it.
An unresolved binding holds the check. A guarded import uses the same publication check.
Python names that start with an underscore stay private.

The Python collector keeps written declarations when a namespace can escape or change at runtime.
It reports the first escape of each directed pair of known modules. An escape inside a site that
already has a window for that pair uses the existing window. An imported object of unknown kind
does not identify a target namespace. It still limits receipts that need a closed namespace.
The outside-file effect still has a window.
An unaliased dotted import binds the top-level package. An escape covers that package and its
scanned descendants, not only the imported submodule.
Signature rules can read the declarations that the collector restores. They keep their checks for
type shapes, class members, and standard-library premises.

## Why

A later re-export hop cannot grant the entry that the caller wrote. An escape can change what runs,
but it cannot change the path in the source file. Do not clear the route or the declaration records
to report that runtime uncertainty.

## Limits

Readers that need the origin still use the route. Construct rules and UML keep their own receipts.
A written module attribute uses the collector's module binding. The written import receipt
does not prove an arbitrary Python receiver.

## Checks

`tests/test_cli_python_held_route.py` checks the written verdict beside a runtime window, an
unpublished IO entry, a guarded re-export, and outside writes. The negative probes keep a missing
or ambiguous binding UNKNOWN. They also reject a written entry that only a later hop publishes.
