# AD-3507: Open reported gap locations in Verification

**Status.** Proposed.

Studio requests gaps with reported locations first. The default query keeps
the order of the stored frame. Both return every gap and its original verdict.
A gap opens source only through an exact path and line indexed in the selected
snapshot. A missing location or source reference stays visible.
