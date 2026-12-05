# AD-3232 Distinguish published names from UML interfaces

**Decision.** The Target component shows `public` and `planned` selectors as
names whose kind is not established. It does not draw the UML interface symbol
for those names. A declared `requires` relation uses a dashed dependency line
with an open arrow. It does not become a realization or an observed call.

**Reason.** A selector does not state the kind of its target. A dependency
permission does not prove a call or a realization.

**Limit.** The current Target publication omits UML entities and relationships.
The map cannot show operations, signatures, class attributes or explicit UML
relationships from the contract. The Core on this branch refuses a directory
contract that carries the tested UML declaration. A separate Core read change
addresses that boundary and still needs integration with Target publication.
No missing type, error, constraint, multiplicity, interface role or relation
is inferred by the frontend.

**Tests.** `tests/test_explorer_react_flow.py` exercises the real Target-Shop
fixture through the Core and Shared Query in Chrome.
