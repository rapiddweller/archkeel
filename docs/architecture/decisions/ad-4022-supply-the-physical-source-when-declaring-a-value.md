# AD-4022: Supply the physical source when declaring a value

A Dart typedef in a part belongs to the library module. Its evidence names the part file.
The module name alone cannot identify that file.

The owner authorized an optional `source_file` parameter on `ValueData::declared` in FACTS.
Dart supplies the physical path. Callers without a path pass `None`.
This keeps the existing Dart grant. Dart needs no direct write access to `ValueData.source_file`.
Store still checks that the library owns the cited part.

`mixin_and_function_alias_keep_part_evidence_without_proving_targets` checks the module, path and citation.
`a_part_alias_needs_the_library_that_owns_its_evidence` checks that Store rejects a different owner.
