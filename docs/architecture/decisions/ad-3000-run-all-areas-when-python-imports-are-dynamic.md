# AD-3000: Run all areas when Python imports are dynamic

Status: proposed, 2026-12-03.

The area selector cannot determine every user of a Python file. A dynamic import can
hide a dependency without naming its loader in an import statement. Every Python file
change selects all areas. This can increase CI time. A partial selection without
evidence can miss a test that uses the changed module.

The selector does not resolve dynamic targets. Non-Python changes keep their existing
selection rules. `tests/test_area_selection.py` checks dynamic imports and a repository
without a visible loader.
