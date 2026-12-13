# AD-3032 Draw published boundaries and ports in the architecture map

**Decision.** Show the direct contents of the current scope as compact tiles.
Place declared layers in rank order, with the highest rank first. Collapse tiles
when the overview would exceed the readable size. Keep the structure tree and
the relation list available. A visual group does not end a dependency.

Show one badge for each published public surface. Open the badge to see the
names and the relations that identify them. Group outside elements by their
published membership. Keep the relation records and evidence reachable from
each group.

Show the declared type tokens supplied for a symbol. Do not derive a signature
from source or use resolved type shapes as declared tokens.

**Ownership.** Shared Query supplies the scope, rank, actual parent chain,
readable names, and relations. The layout uses those records. The browser does
not resolve a dependency or assign a verdict. Discovery uses the same layout
with its observed structure. An absent layer declaration does not create a layer.

**Checks.** Render scopes with two, five and zero declared layers. At 1440 × 900,
check that each default view of the reference snapshot fits at 70% zoom or more.
Check that the unscaled diagram is at most twice the viewport in each dimension.
