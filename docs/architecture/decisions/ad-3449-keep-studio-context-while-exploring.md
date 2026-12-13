# AD-3449: Keep Studio context while exploring

**Status.** Accepted. Recorded after the changes landed.

**Decision.** In Explore, a breadcrumb selects the immediate child of the
chosen ancestor along the prior scope path. Relationship review starts with grants collapsed; the person can open
them. Keep a viewport for each map scope and facet, including when the
verification drawer closes. In a Neighbors mode, lay out the selected item or
group, its displayed relationships, endpoints and their groups. Keep the focus
when a person selects a relationship; a search result on the page selects a new
focus. All restores the overview's positions and viewport.

**Reason.** Navigation and review should retain the person's context. A dense
map needs a smaller working view without hiding the origin of its evidence.

**Alternatives.** Clearing selection or sharing one viewport across facets
loses context. Leaving grants open adds noise. Filtering lines alone leaves
unrelated cards in the layout. A separate neighbor model would duplicate the
published map.

**Limit.** Neighbors uses published, drawable relationships and preserves
internal bundles, outside stubs and incomplete-coverage notices. It does not
infer missing connections or change verification. Search and the tree retain
the published page; focus movements do not overwrite the overview layout.

**Checks.** [Breadcrumb and neighbor browser checks](../../../tests/test_studio_review_usability_browser.py)
cover selection, filtering, search, drag, pan and scope changes.
[Whiteboard checks](../../../tests/test_explorer_whiteboard.py) cover groups,
internal bundles and stubs. [Relationship review](../../../tests/test_studio_review_comparison_browser.py)
checks the collapsed grants. [Facet viewports](../../../tests/test_explorer_map_readability_browser.py)
and [verification drawer](../../../tests/test_explorer_verification_view_browser.py)
check viewport restoration.
