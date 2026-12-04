# AD-3031 Project Studio layout and scope from Shared Query

**Decision.** Shared Query presents the direct children of the open scope.
It reads layer order from the stored Frame. A layer is a navigation group.
It serves each relation with its scope class and origin, independently of
relation kind, resolution and assessment. Only a relation with two distinct
canvas endpoints has a line. External and untargeted relations stay in the
relation list with their evidence. Counts use the underlying site weights.

The Store writes the canonical system rows from Shared Query. The live and
materialized paths return the same rows, counts and coverage. Historic
snapshots project live. The storage layout does not change.

Studio uses the declared ranks to place the lowest layer at the bottom.
Outside-scope endpoints use a separate margin. Dense maps limit visible
lines and prioritize the selected item. The relation list explains those
limits and retains every projected record.

**Reason.** A relation with no in-repository target cannot connect two
architecture boxes. The layer order belongs to the architecture contract.
Studio needs both facts to draw the architecture without deciding it.
