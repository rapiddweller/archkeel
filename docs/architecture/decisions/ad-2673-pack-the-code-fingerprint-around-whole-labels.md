# AD-2673 Pack the Code Fingerprint around whole labels

This replaces the Fingerprint rings in AD-2654. Each ring reserved the size
of its largest circle for every member. Smaller circles left large gaps.

Use a hexagonal grid with one dot per module. Reserve the centre for a full
label when it fits. Keep the same positions across layers and label changes.
The tooltip and inspector give the full name when the pill does not fit.

Place each cluster against the occupied strips from all four sides. Prefer
positions near the centre of the landscape stage. This deterministic layout
samples at most 257 positions per side, then refines the best sample. It does
not guarantee the smallest possible area or the same positions as a full scan.
D3 hierarchy can pack circles
deterministically, but it does not reserve space for pills or fit a landscape
stage. It would add a runtime dependency and still require custom layout.

`tests/test_studio_atlas_browser.py` checks the module count, full labels and
clearance between clusters and between dots and pills in both themes. The shared Atlas marker
still gives the active evidence layer priority over the size hint.
