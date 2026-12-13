# AD-3448: One canvas edge keeps both import evidence kinds

**Status.** Proposed with the change.

**Decision.** Draw internal static imports between the same visible components
as one directed line. Keep each published relation and its aggregate key in the
bundle. The Inspector loads each aggregate independently. The Imports map counts
published records, since those records can refer to overlapping source locations.

**Reason.** Parallel lines made the same component dependency look like separate
dependencies and the sum of the two kinds gave a misleading site count.

**Alternatives.** Keeping parallel lines preserves their visual separation and
clutters the map. Dropping one kind would remove valid evidence.

**Limit.** Module, external and collapsed-layer edges keep their existing
grouping. A published record count does not establish a unique site count.

**Checks.** Whiteboard controls cover differing counts, direction, boundary and
undrawn relations, and single-kind imports. The Studio browser check verifies
the Imports count label and neighbour filtering.
