# AD-3212 Use React Flow for the Target map

**Decision.** The Target map uses controlled React Flow nodes and edges. It reads
the existing Shared Query map pages and artifact kind. ELK places the published
hierarchy. A drag changes presentation positions in memory only. The map does
not write a contract or decide a relation. The Native report stays unchanged.

**Reason.** The owner selected React Flow as the Studio technology. This first
slice tests the Target path before the other views move. It supersedes the
Target layout choice in AD-3206, not its rules for evidence or artifact kinds.

**Alternative.** Extend the existing canvas. This keeps two presentation
technologies and adds work to a path that the owner intends to replace.

**Limit.** Discovery, Verification, search and stories still use the existing
frontend. The old map modules are a temporary production path for those views.
The cutover must migrate those callers and remove the old map renderer after
the owner approves deletion. Positions are lost when the page closes. The map
lists all published relations but draws only edges with two visible endpoints.
The TypeScript collector selects the TSX file but reports a syntax gap at its
import type expression. It also reports gaps for CSS and package conditions.
These gaps need instrument work before the Studio architecture can be decided.

**Tests.** `tests/test_explorer_react_flow.py` exercises Target publication
through real Shop and Empty fixtures in Chrome. `tests/test_explorer_target_browser.py`
checks artifact and unavailable measurement semantics.
