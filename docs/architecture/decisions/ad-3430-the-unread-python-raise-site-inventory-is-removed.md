# AD-3430: The unread Python raise-site inventory is removed

**Status.** Accepted by the owner. It amends [AD-402](ad-402-the-python-raise-site-inventory-keeps-unproved-paths-open.md)
point 1 and point 2, and the **Tests** line of AD-402. Nothing else of AD-402 changes.

**What AD-402 says and what is true now.** AD-402 says that `tests/python_compile_messages.json` pins the files, hashes,
functions, calls and message strings of the CPython sources, that `tests/python_compile_sites.json` has one row for each
pinned call, and that `test_collector_native_python_compile_sites.py` checks both. The reader test was removed in #1133
("Remove what is stale after the deletion of the Python core"), and `python_compile_sites.json` went with it. The messages
file stayed, and no code, test, make target or workflow reads it. This record removes it (488,694 bytes).

**Evidence-retention check.** No record names a duty to keep the file. AD-342 and AD-3244 do not name it (a search finds the
file name only in AD-402). No release step, workflow or `docs/` page reads it as evidence for a published claim.
`docs/known-limits.md` described an opt-in comparison of the CPython sources with the extractor
(`ARCHKEEL_CPYTHON_SOURCES`); that test was the removed reader, so the sentence is removed too.

**Current guarantee after the removal.**
- Enforced: the 100 review sources are refused where CPython refuses them (`tests/python_compile_refusals.json`, read by
  `tests/test_collector_native_python_review.py`), and the H1 to H5 scope and name families hold
  (`tests/python_compile_review_families.json`, read by `tests/test_collector_native_python_review_families.py`).
- Not enforced, and not claimed: the completeness of the raise-site inventory. Its 1,077 rows were `UNPROVED` and its 257
  message witnesses were evidence of a match, not proof of every compiler path. Issue #1072 stays open and the limit stays
  stated in `docs/known-limits.md`.
