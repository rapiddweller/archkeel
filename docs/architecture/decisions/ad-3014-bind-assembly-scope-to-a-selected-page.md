# AD-3014 Bind assembly scope to a selected page

An optional TypeScript scan context names an ordered assembly manifest and a selected HTML page.
The producer checks the manifest, fragment bytes, artifact bytes and one exact inline script in
that page. It parses the assembled bytes once for global writes and maps each operation back to
one selected fragment. This is an observation of inline bytes, not a claim that the browser
executes them. Fragment imports and source identities stay on their existing path.

The producer keeps the page-load facts and their outside holds. Missing, stale, ambiguous, unsafe
or unowned context gives incomplete evidence. Snapshot capture keeps verified bytes and their digest
stable across later reads and aliases. A changed input from an earlier read rejects the capture.
A fragment also loaded as a separate script keeps both its assembled and standalone evidence.

This is lexical attribution, not complete execution coverage. The TypeScript scan records import
and `require` calls, but it does not produce a typed target or an unresolved site for each runtime
dispatch. `GapData.window_inventory_incomplete` can state the missing inventory, but it cannot
name an unmeasured dispatch. The producer therefore keeps that inventory incomplete for every
admitted context. It does not infer a target, reject every call or change a page outside hold.

The generic controls cover a local cross-fragment binding, a real global write, stale or missing
inputs, duplicate inline scripts and a computed constructor dispatch. The constructor control
must remain incomplete even when the lexical attribution succeeds.
