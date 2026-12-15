# AD-4033 Restore Discovery visits in browser history

Workspace owns the browser history of Discovery. A visit identifies the
scope, selection, relationship view, file focus, presentation and Atlas view.
Keep the measured items in the current snapshot. Give the browser only a
key. Never restore an item from another snapshot.

Use the browser's Back and Forward actions for both toolbar and mouse
navigation. Do not reload the document. Reuse the current inventory when
only the file focus changes. Load another scope through the normal map
request, with the same checks for stale replies.
Discard a pending selection if the new page has a different snapshot.
Wait for the file inventory before recording visits again. A temporary
overview must not replace the Forward history.

Atlas stores module and center IDs separately. Returning to a neighbor
restores the original center. A visit is not a copy of the import graph.
