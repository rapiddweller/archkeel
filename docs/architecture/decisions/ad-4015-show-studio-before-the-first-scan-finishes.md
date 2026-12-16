# AD-4015: Show Studio before the first scan finishes

Status: proposed. Extends AD-3925 and AD-4013.

Waiting for the first snapshot before binding the port left users without
feedback. Interactive Studio now serves its assets while the first scan runs.
The CLI still waits for the published path before it prints a JSON result.
Target reads the contract without a source scan.

Studio and MCP use one snapshot session for startup. It joins the worker
before releasing its leases. The shell knows when it checks project files,
calls the Core and builds the snapshot. It does not know the percentage
complete inside the Core.

During startup, `GET /api/v1/overview` returns HTTP 202 with the project,
ordered stages, current stage and elapsed seconds. The client requests the
overview again until publication. Other data requests and writes must wait.
A failed scan returns an error. Neither state represents an empty project.
The instance identity and authorized shutdown remain available.
Only a local `POST /api/v1/startup/retry` can repeat a failed startup.
The request does not start another scan when one is active or ready.
Studio rejects POST on read-only routes with 405 before it checks the
origin or scan state. Each supported write still requires a local origin.
Shutdown signals the startup worker before joining it. The native exchange
stops its own Core process group. A snapshot write already in progress
finishes before the session releases its leases. Studio reports a failed
attempt on standard error. The session keeps the message, not the traceback.

The browser test blocks collection and publication separately. It checks
the current stage, the write refusal, automatic handoff and a failed scan.
