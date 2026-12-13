# AD-2617: Rust inventory receipts hold users and UML imports

A verified compiler inventory can contain unresolved written sites.
Inventory completeness alone does not prove that the scan found all
users of a public item or all edges of a compared UML import scope.

The public-user rule reads unresolved sites from the selected scan.
An unresolved site also prevents a claim that an item has no user.
UML reads unresolved sites from the source module of a relationship
or from the import scope it compares. A proven extra edge remains FAIL.

The compiled controls compare a written user and import with and without
an unresolved invocation. The missing-user and missing-import controls
also check that an unresolved site cannot prove absence.
