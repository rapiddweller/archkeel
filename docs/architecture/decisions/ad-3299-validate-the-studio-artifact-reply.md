# AD-3299: Validate the Studio artifact reply

Studio reads the artifact kind before it chooses the available views. A malformed
reply must not select a view as if the server had sent a valid kind.

The Studio client validates the overview artifact before it returns it. A reply
without an artifact remains a Verification for compatibility with older
snapshots. A present but invalid artifact is an error. The client does not infer
an artifact kind from coverage or another field.

This decision validates only the artifact fields used by Studio. It does not
validate the other overview fields or other operations.

`tests/test_explorer_target_browser.py` checks the three kinds, the older reply
and malformed replies in Chrome.
