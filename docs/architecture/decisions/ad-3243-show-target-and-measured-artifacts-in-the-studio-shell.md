# AD-3243: Show Target and measured artifacts in the Studio shell

Studio uses the owner's shell for every artifact. Design reads the Target. Explore reads the
measured snapshot. The Workspace owns the mode and the UML view with the scope and selection.
The Architecture Client reads the published hierarchy, grants and parsed nodes.

The Target diagram reads the grants for its members. An unknown endpoint produces a visible
count. Export writes one JSON file keyed by the published contract paths. It requires a complete
set of nodes from the same revision. The More menu keeps the Story, Rules and report bridges.

We reject a simulated Explore mode and simulated contract edits. Studio needs a measured snapshot
for Explore and a Contract Writer for editing. This change adds neither. It replaces the Target
use of the measured Whiteboard and Inspector. Explore keeps those components.

`tests/test_explorer_design_shell.py` checks the projection and export.
The Studio browser tests check both modes, navigation, layout and the legacy bridges.
