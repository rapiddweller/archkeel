# AD-3979: Keep the window total across pages

The window total describes the component filter. The cursor only selects the next page.
Counting only the remaining rows makes the total decrease as the reader advances.

Count matching rows before the cursor check in the existing loop.
This is a page size measure, not a decision about open windows.
`tests/test_explorer_mcp_workflow.py` checks two pages under the byte limit.
