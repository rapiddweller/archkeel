# AD-3925: Studio is one command and one running instance for each repository

## Reason

Agents started two Studio processes on two ports: one for Explore and one for `--target`
(Design). Studio already shows Explore, Design, Scenarios and Atlas in one tab. A second
`archkeel studio` for the same repository also started a new server instead of using the
running one (#2664).

## Decision

1. `archkeel studio` is the one standard command. The help text and the agent skill name no
   other command for Explore and Design. `--discovery`, `--target` and `--system` stay as
   special cases for a repository without a usable scan configuration. No flag is removed.
2. Each Studio writes one record `{pid, port, root, shape, token}` to
   `$XDG_CACHE_HOME/archkeel/studio/<hash of root and shape>.json` with mode `0600`. It writes the
   record before it prints the URL, and removes it on exit. The shape is the mode flags
   (`default`, `target`, `discovery`, `system`) and, outside `--target`, the scan configuration.
   The token is random for each Studio.
3. A start without `--port` reads the record of its root and shape before it scans or binds.
   The Studio is live when `GET /api/v1/studio` on the recorded port returns the recorded pid and
   root. A malformed record, a transport error or any other answer is stale. A live Studio is
   reused: the command prints its URL, opens the browser unless `--no-open` is set, and exits 0.
4. `--port` (including `--port 0`) always starts a new server. `--restart` with `--port` is
   refused.
5. `--restart` sends `POST /api/v1/studio/shutdown` with the token in `X-Archkeel-Token` and a
   local `Origin`. The Studio checks the token and calls `server.shutdown()`, so its exit cleanup
   runs. The command sends no signal to a process id. If the request fails or is refused, or the
   Studio is still live after 5 seconds, `--restart` stops with an error and starts nothing.

## Alternatives and limits

A lock file or a daemon adds a second owner of the state. The identity endpoint is the
proof of life, so a dead process cannot be mistaken for a live one.
A start races with another start of the same root: both can bind, and the last record wins.
The shape is part of the match, so `--target`, the default and two configurations are separate instances. A single
snapshot that holds both Explore and the declared Design tables is not done yet.

## Checks

`tests/test_cli_explorer_instance.py` runs real servers. It covers reuse, a different shape or
`--port`, stale records, two roots, the `0600` record, a real `--restart` shutdown, a wrong token,
and a Studio that stays live.
