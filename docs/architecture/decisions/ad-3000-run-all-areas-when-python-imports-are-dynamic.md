# AD-3000: Run all areas when Python imports are dynamic

Status: proposed, 2026-12-03.

The area selector follows written Python imports. It cannot determine the users of a
module loaded through `importlib` or `__import__`. If it finds an `importlib` or
`builtins` import, or a direct `__import__` call, it selects
all areas. This can increase CI time. A partial selection without evidence can miss a
test that uses the changed module.

The selector does not resolve dynamic targets. Other loading mechanisms remain a
limit of this check. `tests/test_area_selection.py` checks aliases, direct imports and
the fallback selection.
