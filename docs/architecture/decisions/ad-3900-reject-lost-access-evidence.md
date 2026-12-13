# AD-3900: Reject lost access evidence

**Status:** Accepted.

Eval owns written Rust accesses. Raw imports remain supporting evidence when Eval has no rows.
Two rows for one written access must not give different bindings. The shell rejects that conflict.
It also rejects an access evidence reference that has no location in the core frame.

The alternatives are to count imports or ignore missing and conflicting evidence. Both can hide
missing information or make the result depend on input order.

This decision checks access references, not every evidence identity in the frame. Finding locations
are already published in their canonical rows.
`test_explorer_review_site_identity.py` checks absent Eval rows and both conflict orders.
`test_cli_native_python_imports.py` removes a location from a real frame and checks rejection.
