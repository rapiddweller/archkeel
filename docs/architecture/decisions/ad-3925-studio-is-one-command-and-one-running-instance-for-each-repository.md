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
2. Each Studio writes one record `{pid, port, root, mode}` to
   `$XDG_CACHE_HOME/archkeel/studio/<hash of root>.json` and removes it on exit.
3. A start without `--port` reads the record before it scans or binds. The Studio is live
   when `GET /api/v1/studio` on the recorded port returns the recorded pid and the same root.
   The mode must also match. A live Studio is reused: the command prints its URL, opens the
   browser unless `--no-open` is set, and exits 0. A stale record is ignored.
4. `--restart` sends SIGTERM to the live Studio of the root, waits, and starts a new one.
   `--port` always starts a new server.

## Alternatives and limits

A lock file or a daemon adds a second owner of the state. The identity endpoint is the
proof of life, so a dead process cannot be mistaken for a live one.
A start races with another start of the same root: both can bind, and the last record wins.
The mode is part of the match, so `--target` and the default are two instances. A single
snapshot that holds both Explore and the declared Design tables is not done yet.

## Checks

`tests/test_cli_explorer_instance.py` covers reuse, a different mode or `--port`, a dead port,
a foreign pid, two roots, and `--restart`.
