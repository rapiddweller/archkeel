# AD-4029 Pack isolated Discovery cards

ELK routes edges across nested groups when it includes all children.
In a flat overview this can put isolated cards in one tall column.
Let ELK pack separate components in flat overviews. Use the same aspect
ratio as the overview without links. Keep nested routing for groups.

Do not add links for layout. A card with no drawn edge can still have
partial call coverage. `test_explorer_map_readability_browser.py` checks
one link among 17 cards and a chain of six columns.
