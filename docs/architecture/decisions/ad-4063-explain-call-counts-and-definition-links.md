# AD-4063 Explain call counts and definition links

The CLI reports collector counts. Studio needs a definition link to draw a resolved
call edge. These counts can differ even for the same scan (#1957).

Explain the difference in the CLI and the Explorer guide. Keep source candidates
separate. Do not infer a link from a name or recommend a SCIP index (AD-2373).
This change adds no call evidence. `test_cli_text_lines.py` checks the explanation.
