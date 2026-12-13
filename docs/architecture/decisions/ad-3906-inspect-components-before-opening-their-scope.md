# AD-3906 Inspect components before opening their scope

A click on a component selects it in Explore. Double-click, Enter or Open enters its scope.
Opening on the first click hid the selected component's interfaces and changed the map.
The Inspector shows purpose, interfaces and findings before relationship details.
One warning describes shared coverage. Each section keeps its own errors and evidence.

The Workspace only offers interfaces from the evaluated contract revision. A different
revision needs a rescan. Missing documents do not prove an empty interface list.
The review API reports omitted records in `drilldown`. Studio shows delivered and total
counts because a response limit can omit every grant or finding. If a truncated reply
omits a section total, that total is unknown. Only Eval decides verdicts.

Scenarios uses the same controls as Explore and Design. The story screen owns its active state.
The map uses the published groups. It does not infer a layer from a card position.

Check `test_studio_explore_interfaces_browser.py`, `test_studio_mode_navigation_browser.py`,
`test_explorer_inspector.py` and `test_explorer_map_readability_browser.py`.
