# AD-2471: Keep each Python module write as a separate site

Status: accepted. Decided by the owner, 2026-12-02.

A Python module can write the same imported module at more than one place. Each use has its own
window. The collector groups the affected modules by source module, evidence site and use kind.
It does not group sites by their affected module.

The existing gap identity uses the reason, the evidence ID and the source module. The evidence ID
uses the source path, line, end line and column. Two writes on one line have different columns.
One site can affect several modules; it remains one window and lists all of them.
The gap identity is for reporting. The approval uses the operation anchor in
[AD-2648](ad-2648-window-approvals-follow-the-operation-not-the-line.md).

The collector test covers two writes, a covered write beside an uncovered write, and a site that
affects a package and its child. Approval matching belongs to the separate one-authority change.
