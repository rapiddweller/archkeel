# AD-4073 Reuse the checked module index

Store built separate module indexes for navigation, bindings and written
calls. Keep the checked files, paths and part owners in the existing
`Envelope` for one admission. A part must be a selected non-module file
with one owner. A runtime gap still needs the module file itself.

Reuse the checked direct-call IDs to reject conflicting compiler and
written targets. Do not retain the indexes after admission or add a
second index to the reply. Eval still decides the verdict.

`validate_tests` checks duplicate names and paths through both inputs.
Only the typed input carries part owners. It rejects duplicate owners
and unselected parts. The Dart import tests cover real part files.
