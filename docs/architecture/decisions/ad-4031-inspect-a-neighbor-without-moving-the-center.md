# AD-4031 Inspect a neighbor without moving the center

Selecting a neighbor used to replace every deck. A second click could
then select a different building in the same position.

Keep the center of the direct import view while the inspector shows
a neighbor. A double-click or the inspector action makes that neighbor
the center. The inspector can also return to the center. Show the
direction of the observed imports in the legend. Keep the full deck view.

`test_studio_atlas_browser.py` checks the inspector and both changes
of center. It uses a module with two consumers and one dependency.
