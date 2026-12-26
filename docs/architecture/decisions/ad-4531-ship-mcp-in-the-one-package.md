# AD-4531 Ship MCP in the one package

**Status.** Decided for issue #3211. This record supersedes the last sentence of the decision in
[AD-1019](ad-1019-list-only-working-cli-commands.md): MCP has no separate command. It also ends
the optional extra that [AD-1017](ad-1017-studio-and-mcp-query-one-local-snapshot.md) assumes.

**Decision.**

1. The package `archkeel` contains the CLI, Studio and MCP. It has no extra.
2. `archkeel mcp` starts the MCP server with the options of the old command `archkeel-mcp`.
   The old command and `python -m archkeel.explorer.mcp` are removed. There is no alias.
3. The command line reads the options in `cli.core_arguments`. The server receives typed values.
   A refusal goes to standard error, because standard output belongs to the MCP protocol.
4. Only `archkeel mcp` imports the MCP transport library. The other commands start without it.
5. The package depends on `fastmcp-slim[server]`, not on `fastmcp`.
6. `server.json` describes the server for the MCP Registry. A final release sends it after the
   upload to PyPI. The release tag gives the version.
7. A Python for Intel on macOS gets no MCP transport. `archkeel mcp` gives the reason and exits 2.
   The CLI and Studio work there. `cryptography` 49 and newer have no wheel for this platform.
   Version 48.0.1 has known vulnerabilities, so ArchKeel does not install it.

**Reason.** MCP is the default way for a coding agent to use ArchKeel. A second command and an extra
gave a user two ways to install a product that could not serve an agent.

**Measurement.** Python 3.11, macOS arm64, with the two Cypher packages and `regex`, 2026-12-26.

| Dependency | Packages | Files without bytecode |
|---|---|---|
| `fastmcp==4.2.0` | 65 | 53.55 MB |
| `fastmcp-slim[server]==4.2.0` | 64 | 53.53 MB |

`fastmcp` is a package without code that installs `fastmcp-slim`. The functions are the same.
A smaller set without the extra `server` does not start a server. The licences are permissive,
except `certifi`, which has the MPL 2.0.

**Alternatives.** An alias for the old command keeps two names for one server. No final release had
the old command. An own MCP server repeats a protocol that a library already serves.

**Limit.** Each installation downloads the MCP packages, also when only the CLI runs.

**Checks.** A test shows that `--version` and `validate` do not import `fastmcp`. The smoke test of the
installed wheel sends `initialize` to `archkeel mcp`. A test compares `server.json` with the package.
