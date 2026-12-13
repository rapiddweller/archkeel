# AD-2676 Project Atlas decks in Studio

Strata uses the Atlas snapshot and selection from AD-2654. Read the nullable
component layer from the same row as the part. Group owners by layer within
each part, then by part if the layer is absent. Show remaining owners in
structural tiers by module count. Deck order does not state a contract rule.

Canvas 2D draws the projected faces and tests the same paths for clicks.
Three.js provides a camera but still needs the deck layout, evidence mapping
and labels. Its renderer adds a dependency for a view that needs only flat faces.
The inspector keeps all modules accessible when buildings hide one another.
Fit the rotated extent before applying user zoom. Shift-drag moves the camera
without changing the angle. At each deck, draw disjoint square footprints in
order along the viewing quadrant's diagonal. A center-depth sort can put a
wide building in front of a narrow neighbor at a shallow angle. In attention
mode, dim buildings do not intercept clicks on evidence behind them.

Only owners with modules have buildings. Conduits show recorded imports between
these decks. An undecided access is not a violation. Only located windows and
gaps mark buildings. The Atlas summary keeps the scope and evidence limits.

`tests/test_explorer_atlas.py` checks declared and absent layers.
`tests/test_studio_atlas_browser.py` checks the camera, controls, module selection
and single Atlas request in both themes.
