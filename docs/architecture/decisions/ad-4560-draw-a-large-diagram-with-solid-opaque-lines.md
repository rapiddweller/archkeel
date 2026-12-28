# AD-4560: Draw a large diagram with solid, opaque lines

**Status:** Accepted, December 2026 (owner approved the `uml.provides:isDenseRelationCount` operation and AD-4560 for the reviewed scope of PR #3241).

UML draws a dependency as a dashed line. The browser paints each dash on its own.
A diagram with 1,371 lines had about one million dashes. While a person panned, the GPU was 97 % busy
and the page drew 14 to 30 frames per second. With this rule it draws about 61, with the GPU 15 to 32 % busy.

A diagram with more than `denseRelationLimit` lines (32) draws every line solid and opaque.
Design and Explore call `isDenseRelationCount` and share the same style rule. The `uml` module owns both.
The legend states the deviation: "Dependency (drawn solid on a large diagram)".
A diagram at or below the limit keeps the UML dash.

A muted line has a mixed color, not opacity. The browser composites each translucent line on its own.
A proven violation never fades: its line and arrow head keep the full fail color.
On hover and focus, a muted line and its arrow head take their full color.
The selected line of a UML board stays about 2.5 px wide on screen at every zoom.

Rejected: a dash that depends on the zoom. The number of dashes, not the zoom, is the cost.
Rejected: a canvas renderer. It adds a second drawing path and loses keyboard access to each line.

Limit: the rule makes a large diagram fast, not readable.

Test: `tests/test_studio_dense_diagram_browser.py`.
