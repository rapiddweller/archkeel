# AD-3029 Page the result of a complete Studio scope

**Decision.** Follow the existing hierarchy from system to part, component, module and symbol.
Build the map from the whole scope before applying the page limit. Bind the cursor to
the snapshot and scope. The final page marks the end of transport. Scan coverage stays separate.
Studio opens a scope after it receives all its pages.

The pinned Explorer session keeps the projection while the scope has more pages.
It drops the projection on the final page or at session end. The memo holds at most
four unfinished scopes. If it drops an older scope, that scope must start again.

Boundary cards use the indexed endpoint and its real parents. Unlinked relations have
no invented endpoint. They stay in the relation list. Display groups stay outside the
architecture model. Aggregate lookup returns every contributing relation and its origin counts.
Model imports and static import sites keep separate counts and evidence. Studio shows
one line when both kinds share a directed pair.

**Reason.** Paging elements before projecting edges drops dependencies between pages.
An edge cap also hides dependencies in small scopes with many call sites.

**Alternative.** A separate Studio graph would duplicate the Shared Query and its relation rules.

**Limit.** Dense maps show routes on selection. The relation list keeps all map relations
available. A signature is shown from its indexed declaration source when available.

**Checks.** Query tests reunite pages, follow boundary cards and list aggregate evidence.
Browser tests follow map routes to evidence, including when a label does not fit.
