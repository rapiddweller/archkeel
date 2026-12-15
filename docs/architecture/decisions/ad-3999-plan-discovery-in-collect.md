# AD-3999 Plan independent Discovery scopes in Collect

Supersedes the same-directory refusal and Core ownership rules in AD-3998.
A Cargo package and a Python distribution can share a directory while
owning disjoint files. Picking one language loses sources. Running every
manifest independently can count Cargo members twice.

Studio and MCP use the same live mode selection. Explicit configuration
retains precedence. Collect enumerates Git-visible projects using the same
detectors as standalone resolution. Each detector describes its source
layout. The project manifest follows the request into the producer.
Discovery may choose a supported Python target inside the declared range.
Standalone resolution and verification retain their stricter rules.

Collect binds projects to one repository snapshot and considers parent
directories before descendants. A manifest already observed by a workspace
is covered. Selected paths without a file observation remain eligible for
an independent child (#2780). A second claimant of an observed file is withheld as a
whole, including any unique files. Its gap cites the owners and witness.
A malformed manifest or failed producer leaves a project gap alongside
healthy siblings. If none succeed, the scan fails. Snapshot, scope and
Store validation failures remain fatal. A Rust panic or process resource
limit cannot be isolated by this policy.

Core projects validated observations and diagnostics. The snapshot keeps
the full list. Interactive summaries show at most five project reasons.
Discovery never infers permissions or publishes a verdict. The CLI, MCP
and Studio do not implement language detection.

Exercise the boundary with tests/test_discovery_projects.py, the nested
scope tests in tests/test_cli_init_typescript_scope.py and the real stdio
rescan in tests/test_mcp_discovery_workflow.py. See #2766 and #2759.

## Publication under concurrent use

Ruff produced a SQLite generation of about 978 MiB (#2778). The original
1 GiB shared cache could not hold an active snapshot and its replacement.
Keep the per-generation limit of 1 GiB and reserve two generations of
published data globally. A repository can stage one private build of at
most 1 GiB outside that published budget. Disk use during simultaneous
builds therefore depends on the number of repositories. A crashed writer's
staging file is reclaimed by the next build for that repository.

Only eviction and atomic replacement require the global lock. Serializing
population across repositories previously made unrelated opens time out.
Reject an oversize generation before eviction and protect active leases.
The store tests exercise these cases with small explicit budgets.
