# AD-3620. Discover MCP edits in the active session

**Status.** Proposed.

A pinned session could edit the live repository. A second list of tool
names advertised writes even when a session could only read. The edit
summary also parsed the CLI text and stopped at the first closing brace
of a nested object.

The shell registers both writers only in editable modes. A pinned client
can still inspect the live contract and the saved evidence. Its rescan
returns a refusal. Session diagnostics read the registered tools from
FastMCP. The session mode determines what a rescan can refresh. Only a
live verification scan can verify the updated contract against code.

The shell describes the Writer request fields once for CLI help, the MCP
tool list, the session summary and the generated Studio edit union. Studio
selects the edits and nested payloads that its forms can stage. The tool list includes a compact
schema for all edit operations. In an editable session, call
`contract_edit_schema(op)` for the nested JSON Schema of one edit.
The shell reads the generated marker-6 definitions and follows their
references. Sending all rule forms and recursive types with every tool
list would make the common read path more expensive.

The schema describes request structure. It cannot prove a reference
resolves or a revision is current. The Core Writer still checks the
edit and returns its outcome. No edit grants authorization. A second
validator in the server would hide the Writer's structured refusals.

The Writer has no generated schema for its tagged edit envelope. Keep
the client field list in sync when that envelope changes. The
[edit examples](../../../tests/test_mcp_edit_schema.py) exercise each
listed operation against the schemas and the Writer. The [stdio
tests](../../../tests/test_mcp_transport_workflow.py) compare tool
discovery and session diagnostics and attempt both writes while pinned.
