# AD-3236: Use one React Workspace for all Studio artifacts

The Studio uses one React entry for Target, Discovery and Verification. The Application reads
the artifact and gives the Workspace the artifact kind. The Workspace owns scope, request order,
facet and selection. It gives the Whiteboard and Inspector the same published map records.

The Workspace reads all pages before it replaces a scope. A failed page leaves the last complete
scope available. An older request cannot replace a newer scope.

Do not branch between React for Target and the legacy map for other artifacts. That split gives
navigation and selection two owners. Do not port Story or Rules in this change. One bridge keeps
their DOM views and their existing query operations. This change keeps the legacy files for an
owner decision on removal.

The Workspace checks in `tests/test_explorer_client_boundaries.py` cover scope completion, stale
replies and facet availability. The Studio browser tests cover the shell and the legacy bridge.
