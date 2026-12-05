# AD-2415: Measure system connectors in the core

Status: accepted. Decided by the owner, 2026-12-02.

This decision supersedes the cross-language source hints in AD-1017. The snapshot,
the measured relationships and their MCP queries remain.

The shell does not read source to infer process or HTTP connections. A matching URL
or a process call does not prove a connection between system parts. Remove those
hints rather than presenting a guess as a candidate connection.

After 5.0, a core collector named `connectors` measures connections at system level.
It covers process launch, HTTP routes, embedded assets and the core protocol. It binds
both ends exactly. A connection that it cannot bind is a window or a gap, never a
pattern candidate. This decision does not implement that collector.

New Explorer snapshots contain no shell-derived connection hints. A previous snapshot
that contains them is refused and must be scanned again. Previous snapshots without
those hints remain readable.
