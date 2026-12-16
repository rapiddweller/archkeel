# AD-4058 Keep resolution and registration at their owners

**Reason.** The self-check found a cycle between the Python member index
and annotation resolution. The contract handlers imported FastMCP. The
matrix imported three names from internal Atlas modules.

**Decision.** The member index resolves annotations against its bindings.
Annotation syntax and type shapes have no dependency on the index.
The MCP entry point registers the handlers that the session permits.
Only this entry point imports FastMCP. The matrix reads group routes and
record labels through the existing Atlas entry point.

The matrix uses the Workspace filter even when coverage omits `observed_only`.
Atlas reads the same scoped database as the map before it groups modules.
Keep a separate projection for each filter state. Component totals from the
scan have no per-module breakdown. Label them separately.

**Checks.** Exercise Python mapping and re-export cases, contract edits,
and directed matrix cells. Run the system check against the same grants.
