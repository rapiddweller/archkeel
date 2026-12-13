# AD-2415: Measure system connectors in the core

Status: accepted. Decided by the owner, 2026-12-02.

This decision supersedes the cross-language source hints in AD-1017. The snapshot,
the measured relationships and their MCP queries remain.

The shell does not read source to infer process or HTTP connections. A matching URL
or a process call does not prove a connection between system parts. Remove those
hints rather than presenting a guess as a candidate connection.

## Amendment (2026-12-12)

The owner moved process and HTTP measurement to 5.0. Embedded assets and the core
protocol remain after 5.0.

A linked system Explorer scan joins the source facts from its parts. It reads optional
deployment bindings from `.archkeel.connectors.json` in the repository root. Each connection
keeps the call and target evidence and the declaration that selects the deployment target.
The declaration grants no permissions. Eval continues to decide architecture rules.

The first process form is a direct call to the standard-library Python `subprocess.run`
import, with an absolute executable in a written argument list. A `processes` entry names
`executable`, `part`, `manifest`, and `bin`. The selection requires a unique declared Cargo
binary and its observed `main` definition.

The first HTTP form is a direct TypeScript GET through `node:http` or `node:https` to a
literal URL. An `http` entry names `origin`, `part`, `file`, and `app`. The selection requires
a unique literal GET registration and observed handler in the named Python FastAPI
application. Service origins and route paths are exact. The route reader admits a
module that creates one app and registers routes directly on it.

A runtime selection is a window. An unread or ambiguous target is a gap. Neither
adds a path across the boundary. The two measured forms describe the written
connection under the named deployment declaration.

New Explorer snapshots contain no shell-derived connection hints. A previous snapshot
that contains them is refused and must be scanned again. Previous snapshots without
those hints remain readable.
