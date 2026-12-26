# AD-4066 Share Python literal escapes

**Status:** Superseded by [AD-4524](ad-4524-keep-python-signature-source-text.md).

The owner approved `literal_body` instead of `printable` on the FACTS port.
The old contract called a Rust character text. Adding a new contract type
would still leave two implementations of Unicode escapes.

FACTS uses the same character writer for Python `repr` and literal bodies.
The Python unparser still selects quotes. Only the literal body can retain
raw tabs and newlines. Carriage returns always use an escape.

Compare both modes with CPython. Check quotes, backslashes, control characters,
Unicode planes and a character that became printable in Python 3.12.
