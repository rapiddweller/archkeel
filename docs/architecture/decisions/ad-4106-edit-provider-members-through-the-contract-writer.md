# AD-4106: Edit provider members through the Contract Writer

**Reason.** A provider can publish members without an operation under
[AD-4105](ad-4105-publish-member-grants-in-a-provider-interface.md).
The existing `add_interface` edit requires an operation.

**Decision.** The CLI, MCP and Studio use `set_interface_members` on the existing Writer.
The edit replaces `uses` on one named interface. It preserves all operations.
A nonempty list can create an interface with `operations: []`.
An empty list clears the members only if the resulting contract is valid.
The Writer checks the expected revision and validates the whole tree before writing a draft.
Only the owner can authorize the change.

**Limit.** Adding a member affects all consumers that select the whole interface.
Studio shows those consumers before the edit. Selecting one operation grants no interface members.

**Evidence.** `tests/test_mcp_edit_schema.py` exercises the edit and invalid changes.
`tests/test_explorer_authoring_structure_browser.py` checks the Studio form.
