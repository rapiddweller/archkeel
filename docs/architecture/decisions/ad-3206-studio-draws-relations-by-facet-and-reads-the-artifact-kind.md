# AD-3206 Studio draws relations by facet and reads the artifact kind

**Decision.** Studio shows one facet of the published relations at a time:
Structure, Declared, Imports, Calls, Interfaces. A facet selects relation kinds
from the Shared Query reply. It computes no relation. Diff opens the Native
report, which owns the comparison.

Studio draws each line of the open facet from tile border to tile border. A neighbour gets
a straight line. Any other pair runs below the tiles and, across rows, along a lane in the
padding of the scope, so no line crosses a tile or a band title. The route is a pure function
of the layout boxes, so two runs give the same coordinates. The arrowhead tip is on the border
of its box. An arrow into a folded band points at it. A relation into a folded band ends on the
band. A relation that names the open scope is counted as not drawn, because Shared Query marks
it not drawn. A dense facet is faint until the user selects an element. Then the lines of that
element have full strength and the others stay visible at low strength.

One counter line states what is drawn, what lies inside one element, what is
limited, what is in other facets, what is outside the scope, what has no linked
target, and whether coverage is incomplete. The relation list opens from it.
Outside scope lists the relationships of the selected facet. External resources list imports
separately. An aggregate keeps the published target name for that list.
The map gives tiles enough space for the arrow and the port badge.
When folded bands give several relations the same direction and route, one line shows them.
Selecting that line lists each relation. The counter reports the shared lines.
Opposite directions use separate lanes between the visible bands. Selecting any participant
highlights its shared line.

Studio reads `artifact.kind` of the `overview` reply once at start. A reply
without `artifact` is a Verification. For a Target, Studio shows the contract
revision and no source check: no verdict, finding, window or coverage text, no
Rules and Native report link, no As-Is facet and no Diff. A planned component
has a dashed tile. A `null` measured count or `null` coverage means not measured.
Studio shows an em dash and never a zero. For a Discovery, Studio offers no
declared facet and no verdict link.

**Reason.** The compact map drew no relation, so the owner could not read the
architecture. A facet keeps the picture readable. The artifact kind is the
only fact that Studio needs to avoid inventing a source check.

**Rejected.** A frontend diff of declared and observed pairs: it is a second
architecture semantic. ELK for this layout: the band layout is already
deterministic and fits by construction. A zero for a missing count: it reads as
a measurement.

**Limit.** A straight orthogonal route can pass under a tile or a band title.
Studio does not group layers that the query does not publish as groups; it
names the declared layer on the tile instead. Diff is a link, not a facet view.

**Tests.** `tests/test_explorer_generic_browser.py` (datasets with two layers,
five other layers, no layers and 80 components: fit, overlap, cut labels,
arrowheads on the border, equal coordinates in two runs).
`tests/test_explorer_target_browser.py` (Target, Discovery, old reply, null
counts, empty Target).
