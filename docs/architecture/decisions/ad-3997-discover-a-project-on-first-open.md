# AD-3997 Discover a project on first open

This decision supersedes the Discovery configuration requirement in AD-3020.
Verification still needs intent. Studio uses Discovery when no contract exists.
It sends the same optional configuration request as explicit Discovery. The
core owns project detection and refuses ambiguous layouts. An explicit config
takes precedence. Do not write a draft or duplicate manifest rules in the CLI.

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
