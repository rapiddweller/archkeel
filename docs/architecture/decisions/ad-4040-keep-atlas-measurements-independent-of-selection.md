# AD-4040 Keep Atlas measurements independent of selection

The largest file hid smaller files that exceeded the line limit. Selection also
changed roof colors. A reader could not distinguish a measurement from a link.

Explorer supplies the default line limit from the map hint. Atlas uses five
display bands with boundaries at 30%, 60%, 100% and 200% of the limit.
The first value above the limit enters the fourth band. An unmeasured file
has no band. For other metrics the initial display limit is the rounded-up
square root of the observed maximum, with a minimum of one.
The reader can change the display limit per metric. Only Eval decides compliance.

All decks draws the selected module's observed imports separately from tower
colors. The inspector lists both directions. Direct imports keeps its own center.
Fingerprint reserves label space only when labels are visible.

Discovery Atlas can hide modules by test path. The shared query removes both
ends of affected routes before it counts group imports. It retains the original
group identities and per-file measurements. Local neighbor counts use visible
endpoints only. The view filter does not change the snapshot or verification.
It can miss inline tests and hide non-test helpers in test folders.
