# AD-4561 Keep declaration spans and line links

Proposed clarification of [AD-4462](ad-4462-reuse-code-evidence-within-one-snapshot.md).

A line can contain several declarations. In `const seed = () => () => 1`, the
call to `seed` selects the outer function. Sharing the first recorded column
on the line can point to the inner function even when the target ID is correct.

Report keeps the first recorded declaration span as the anchor in each store.
It reuses the line row only if both the column and the end line are present
and match. A conflicting or incomplete span needs an exact site row. An
absent coordinate stays absent. A missing site supplies no anchor.

The declaration keeps its line reference for source excerpts. A reference
that includes the end line would change when the body grows. Readers use
the explicit declaration link when present. Code can omit the single site
from the body when the typed row already supplies both the span and the link.

The cost is an extra site for a conflict or incomplete position. This does
not resolve an unknown call or choose between several declarations.

The symbol anchor test checks two columns and a missing column on one line.
`test_call_target_keeps_its_column_and_line_link` checks the stored target,
definition search, call path location and source link.
