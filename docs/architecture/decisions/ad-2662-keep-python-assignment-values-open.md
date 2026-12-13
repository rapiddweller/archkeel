# AD-2662: Keep Python assignment values open

[AD-2260](ad-2260-doors-and-windows-the-one-model.md) rules 6 and 10 exclude value flow.
`getattr(x, n)` stays a window after `n = 'a'`. A plain literal argument still uses
the written-name check.

`p = pub` does not bind a module target for a later write through `p`. The assignment
still hands on the written import. The write has its own window, with the statement
and site as evidence and an empty module list. Its possible effect spans the scan.
Each operation has its own approval.

The import collector builds each module's typing-guard bindings once. It uses the same
bindings when it records import statements and attribute reads.
