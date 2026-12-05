# AD-3232 Distinguish published names from UML interfaces

**Decision.** The Target component shows `public` and `planned` selectors as
names whose kind is not established. It does not draw the UML interface symbol
for those names. A declared `requires` relation uses a dashed dependency line
with an open arrow. It does not become a realization or an observed call.

**Reason.** A selector does not state the kind of its target. A dependency
permission does not prove a call or a realization.

**Limit at this decision.** The Target publication omitted UML entities and
relationships. [AD-3233](ad-3233-publish-declared-uml-with-the-target-snapshot.md)
adds a path for declared UML without inferring missing information.

**Tests.** `tests/test_explorer_react_flow.py` exercises the real Target-Shop
fixture through the Core and Shared Query in Chrome.
