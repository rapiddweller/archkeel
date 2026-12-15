# AD-4033 Restore Discovery visits in browser history

Workspace owns the browser history of Discovery. A visit identifies the
scope, selection, relationship view, file focus, presentation and Atlas view.
Keep the measured items in the current snapshot. Give the browser only a
key. Never restore an item from another snapshot.

Use the browser's Back and Forward actions for both toolbar and mouse
navigation. Do not reload the document. Reuse the current inventory when
only the file focus changes. Load another scope through the normal map
request, with the same checks for stale replies.

Atlas stores module and center IDs separately. Returning to a neighbor
restores the original center. A visit is not a copy of the import graph.
