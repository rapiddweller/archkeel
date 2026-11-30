# AD-2120: The release gate reads typed scope holds

Status: accepted. Amends [AD-2030](ad-2030-the-final-release-keeps-the-window-inventory-and-rejects-new-windows.md).

## Reason

In the saved release rehearsal, the Native run scope reports 5,540 held pairs. The window
inventory contains 5,108. UNKNOWN door rules report the other 432. A separate block for the
aggregate scope keeps the release blocked by old windows even when the window comparison passes.

## Decision

- The core emits `scope_holds` by inventory. Each part reports its count and every typed hold,
  including causes after the first one. A hold carries its gap ID and pair when known.
- A link names the exact window ID or the exact hold on an UNKNOWN door. The core derives both
  links from its existing decisions. A shared module pair alone does not identify a hold.
- A window in the complete inventory uses the AD-2030 comparison. An UNKNOWN door still blocks
  through its rule row. An unmatched hold blocks with its pair and cause.
- A typed hold on an UNKNOWN door in the trusted base makes its directed module pair known.
  If the candidate reports a runtime window on that pair, list it under `door_hold_became_window`
  with the old hold IDs and the new window ID. A different pair still blocks when open.
- Missing, incomplete or inconsistent evidence cannot clear a scope hold. The gate does not
  read meaning from the scope display text. A saved frame without the new evidence still blocks
  when its scope is undecided.

The core keeps its original verdict and display reason. This changes only the release decision.

## Limits and checks

The gate rejects a mounted pair state that can hide another scope cause. It cannot infer
completeness from the first cause or from a count that matches a window inventory.

The release tests cover a missing link, a link with no match, a window-only hold, an UNKNOWN door
hold, and a short receipt. The report test binds a scoped hold to the exact gap on an UNKNOWN door.
The comparison tests cover a door hold that becomes a window, a fresh route, and a window
that disappears when a different route appears.
