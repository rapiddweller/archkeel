# AD-2491: A Python navigation import must bind the written name

## Decision

The Python producer checks that a cited import binds the written call name or attribute site.
A local target and a matching declaration do not identify which alias the caller reads.
The producer checks this binding after the Store checks record IDs and evidence.
A receiver call also needs its written method name to match its typed method declaration.

An archived reply keeps its candidate, but it loses linked producer authority.
Its source-call coverage cannot become complete from an archive claim.

## Rejected alternative

Do not teach the shared Store how Python import aliases work.
Do not compare source excerpts to reconstruct a binding.

## Limit and check

The check covers direct imported names and qualified attributes with a cited source site.
The tests `a_real_import_id_cannot_be_substituted_for_another_alias_of_the_same_class`
and `a_qualified_call_cannot_borrow_the_other_import_site` change one real import ID at a time.
`a_receiver_call_cannot_borrow_another_method_of_the_same_class` checks live and saved replies.
