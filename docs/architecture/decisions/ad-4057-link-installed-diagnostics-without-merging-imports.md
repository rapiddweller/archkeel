# AD-4057 Link installed diagnostics without merging imports

**Reason.** Different installed entry points can reach the same unresolved
loader. Each importer must retain its location and path through the package.

**Architect decision.** The TypeScript collector can use the FACTS variant
`GapFact.SourceResolutionGap` and the field `GapData.message` for this diagnosis.

**Decision.** Reuse the installed closure's first witness. Publish the witness
file and diagnostic in the existing message. Keep the route in the reason.
The gap key and the evidence still identify the importing site. The limit on
the installed closure does not provide a witness.

Explorer links equal nonempty messages within one source and gap kind.
It uses the first gap ID as a handle within the snapshot. Studio and MCP
show the same links across pages. The total counts matching gap rows,
not unique files, runtime calls or dependencies. No consumer parses reasons.
Read the four record fields as data. A mapping pattern compares literal
keys and triggered four string comparisons in the self-check.
Studio follows the existing verification cursor until it has all requested
rows. A page without another matching gap does not end the search. Stop
on error, a closed view, a cleared selection or the end of the stream.

**Limits.** The first witness does not enumerate every possible execution.
A computed loader still blocks proof. The change cannot enable PASS.

**Checks.** Exercise distinct entry points with one escaping loader, two
source importers, an installed package without a blocker, absent messages,
different locations and a different gap kind with the same message.
