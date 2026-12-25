# AD-3997 Discover a project on first open

This decision supersedes the Discovery configuration requirement in AD-3020.
Verification still needs intent. Studio uses Discovery when no contract exists.
It sends the same optional configuration request as explicit Discovery. The
core owns project detection and refuses ambiguous layouts. An explicit config
takes precedence. Do not write a draft or duplicate manifest rules in the CLI.

Amended on 25 December 2026 (lead approval). A contract requests Verification,
with or without `archkeel.toml`. Only when the core finds no single project does
Studio or MCP open Discovery, and it shows that reason. `rescan` chooses the mode
again. The core sends the typed refusal kind `no_single_project`; the shell reads
no text. Each other refusal, such as a broken contract, stays an error. An explicit
`--discovery` or `--system` keeps its mode for the whole session.

The earlier rule opened Discovery for a contract without its own `scan`. A user who
wrote a first draft then got no verdict, also after a restart.

A verdict on a draft names its basis in one line of the shell: "Contract:
uncommitted draft, not authorized" when Git shows an uncommitted contract file,
otherwise "Contract: authorization not checked". The CLI, MCP and Studio show the
same line. It changes no verdict (AD-3247).

A TypeScript project can include tests that import the TypeScript compiler.
Its installed JavaScript entry exceeds the per-file limit. When the compiler
has already collected the project and a detached installed entry exceeds that
limit, transfer the size failure to the existing installed import blocker.
The gap names the file and cites the importer. Keep earlier input failures and
oversized required sources fatal. Do not increase the limit or omit tests.

The optional TOML Studio tests exercise first open and ambiguity. The native
oversize tests distinguish required sources from detached entries.
The TypeScript scope tests require UNKNOWN for the incomplete dependency
and FAIL when a forbidden import is present.

Keep installed compiler inputs distinct from source files omitted by tsconfig.
The compiler reports the installed set. The collector uses that set to label the
gap without changing the coverage decision. The selected and unimported cases
in test_cli_core_ts_config_dropped.py check the distinction.
