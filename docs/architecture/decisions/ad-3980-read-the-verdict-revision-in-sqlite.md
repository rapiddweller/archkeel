# AD-3980: Read the verdict revision in SQLite

The verdict query needs the revision, not the findings of a verification.
Use SQLite JSON functions to select the revision before Python reads the row.
Keep the verification object when the revision is absent. Only a frame without
that object uses coverage to find a common Git revision.

SQLite still reads the document. A second stored revision or a new cache adds
another identity to maintain. The projection needs neither.
`tests/test_explorer_identity.py` checks the transfer size.
`tests/test_explorer_identity_and_runs.py` checks a missing revision.
