# AD-2592: Python construct coverage follows the written form

Status: accepted. Addresses #1537. Updates AD-737 and AD-1496 for string comparisons.

The survey reuses its annotation proof for modules whose initialization is closed and whose
imports and namespaces are observed. This proof resolves nominal annotations such as `Connection`.
The written `Any` detector still records its positive sites. An unresolved annotation keeps its
module gap and the source of the first unread form.

An ordinary call does not hide a written string comparison. The survey reads both operands of
each `==` or `!=` pair. A written string or bytes literal, including a sole direct binding to one,
is a site. A numeric literal or a lookup key does not state a string comparison operand.
Unresolved operands, pattern matching, and known comparison callables that the survey cannot
read as written comparisons keep a gap with source evidence in the module that contains them.
The survey does not infer a runtime operand type or claim complete selector coverage.

Blanket downgrades hid the cause in the clean F-architecture fixture. Treating every unread
operand as clean can hide a comparison through an imported name. The scoped records keep
that case open.

`test_cli_python_any_identity.py` checks the clean fixture and the two planted violations.
`test_cli_python_profile_limits.py` checks literal, constant, imported, and indirect comparisons.
