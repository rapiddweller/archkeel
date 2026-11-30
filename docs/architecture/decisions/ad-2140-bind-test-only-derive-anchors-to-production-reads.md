# AD-2140: Bind test-only derive anchors to production reads

**Status.** Accepted. Extends AD-2040.

**Decision.** A plain `test` predicate in `cfg_attr` marks its nested derive as test-only.
The derive cannot anchor a runtime pair in a scan that excludes tests if every verified
configuration read its file in a production Cargo unit. Keep the written item. Keep the
anchor if a configuration, unit receipt, or production read is missing.

**Why.** A production unit can read a file without expanding the test-only derive.
The test unit can still supply an impl to the reach model. The same file can also
contain a production derive. The source and compiler checks must agree before the
scan drops the test-only anchor.

**Limit.** Other predicates still need proof. A separate production derive or trait impl
in the same module can still anchor a pair. This change keeps the merged compiler facts,
so a test impl can still veto exclusion there.

**Checks.** `test_collector_false_pass_rust_test_derive.py` compiles the test-only,
feature-active, mixed-file, and unread-file cases. Only the test-only case with a
production read in every configuration closes its runtime pair.
