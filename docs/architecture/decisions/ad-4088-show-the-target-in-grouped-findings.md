# AD-4088 Show the target in grouped findings

Two differences can have the same binding and source line. The IDs
alone do not tell a reader which variant differs. Studio shows the
published target with each finding unless the binding already shows it.
Studio does not parse the target or infer a correction.

`test_explorer_grouped_findings_browser.py` checks the target next to
the contract reference and suggested action.
