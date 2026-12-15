# AD-4013 Start MCP before the live scan finishes

The first scan of Marimo exceeded a client's 140-second initialization limit
(#2781). A longer timeout still ties the stdio handshake to repository size.

Bind the project, Core and scan mode before serving tools. Run the initial
live scan in one session worker. Use the same Explorer preparation and
lease rules for startup and rescan (AD-1020, AD-3436, AD-3999).

`session_info` reports `scan_state`: `pending`, `failed` or `ready`.
The middleware reads only the tool name. FastMCP owns the concrete request
type. The shell does not depend on its transport package.
Only `ready` exposes a snapshot. The first overview must succeed and the
rescan recipe must be attached before publication. A tool registration
does not prove readiness. Do not serve an older snapshot, an empty page
or code-only diagnostics in place of a pending or failed scan.
Use the same session state for diagnostics and tool dispatch. Until `ready`,
allow only `session_info`. Code queries can start an independent scan and
contract tools can change the worktree without reading the first snapshot.
Checking only snapshot reads misses both paths.

Restart after an initial failure. A later failed rescan retains the previous
published snapshot. Target and pinned sessions still open synchronously.
Code-only sessions scan on demand and have no snapshot startup state.

On disconnect, wait for the worker before closing its leases. The synchronous
Core call has no cancellation handle, so shutdown can wait for it to finish.
An abandoned worker must not write into a closed lease stack.

`tests/test_mcp_initialization.py` blocks publication, rejects an unreadable
snapshot and checks cancellation, rescan and pinned reads. The Discovery
and transport workflow tests check actual stdio clients.
