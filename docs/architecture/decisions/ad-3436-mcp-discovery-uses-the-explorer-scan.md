# AD-3436: MCP Discovery uses the Explorer scan

MCP accepts `--discovery` for a live observed-only session. Startup and rescan use the
same scan as `archkeel explore --discovery`. The session reports no verification verdict.
`--system`, `--target` and `--snapshot` cannot be combined with Discovery.

A separate MCP scan would duplicate Discovery semantics. Default MCP mode remains
Verification. Discovery still requires the Explorer's Git and scan configuration inputs.

The stdio workflow test starts without a contract, reads the Discovery state and rescans it.
