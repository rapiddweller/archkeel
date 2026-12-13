# AD-3632 Record Studio users of shell operations

The owner confirmed five external users for SHELL-PUBLIC-HAS-A-USER.
The Studio client in src/studio/src/api calls the local HTTP server.
The handlers in src/archkeel/cli/core_explorer_http.py invoke these operations.

| Operation | Request under /api/v1 |
| --- | --- |
| explorer_queries.query | GET review and other snapshot queries |
| core_contract.read_tree | GET contract and contract/revision |
| core_contract.run_edit | POST contract/edit |
| explorer_stories.list_stories | GET stories |
| explorer_stories.read_story | GET stories with the id parameter |

The revision request uses read_tree. The rescan request calls
run_rescan. The release runner does not use parse_scan_toml.
Check the three former exceptions as regular names.

This decision records the scope of the exceptions. It gives no
approval to a runtime window or to another external user.
