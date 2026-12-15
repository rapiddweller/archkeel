# AD-4026 Open Studio links by snapshot ID

Studio already knows the element ID of a recorded relation. A name search
can miss that element on the first page. Increasing the page size does not
solve this problem.

Use the existing exact search for links outside the loaded map and for
incomplete endpoints. The API client validates item pages and rejects a
wrong ID, a stub, a different requested snapshot or a continuation.
An empty result does not prove that the element is absent from the source.
Keep text search for user queries. Eval still owns all verdicts.

The HTTP server owns the Studio files and the project label. A snapshot
session can rescan without loading HTML. The project folder identifies
the checkout. The contract still names the system in the tree.

`workspace_selection.test.ts` checks identity and stale replies.
`test_snapshot_map_state.py` checks concurrent and failed rescans.
`test_explorer_studio_semantic.py` checks both names in the browser.
