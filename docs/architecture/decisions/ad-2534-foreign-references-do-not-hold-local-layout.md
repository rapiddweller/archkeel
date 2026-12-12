# AD-2534: Foreign references do not hold local layout

**Status.** Proposed.

A contract reference outside the scan namespace can leave the result UNKNOWN.
The root layout rule reads the measured children of its root. A foreign
contract reference cannot change those children, so the layout receipt omits
that hold. The run and other rules keep it. Missing layout evidence still
holds the layout rule.

Rejecting the type or hiding the whole-run hold would lose the diagnostic.
The native scan test covers clean layout, clean layout with a foreign type,
an extra child, an unreadable child, and a root outside the scan.
