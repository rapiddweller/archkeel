# AD-2897: Keep the written Rust caller

**Status.** Proposed for review. Amends AD-4412.

The code index can know the caller without compiler evidence for the target.
The syntax scan carries the name and position of the enclosing declaration.
The Rust producer looks up the file, line, column and name in the definition
index. Only a unique anchor in the same module can supply the caller.
Nested items, closures and async blocks do not borrow the outer caller.

The target remains a navigation candidate. Explorer only publishes the
producer's evidence. `test_mcp_code_analysis.py` checks both directions through
the public code API and SQLite. `analyzer_tests.rs` checks method and closure sites.
