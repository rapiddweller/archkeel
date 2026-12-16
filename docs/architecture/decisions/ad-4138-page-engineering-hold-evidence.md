# AD-4138: Page engineering hold evidence

An engineering hold can contain more gap IDs than fit in an Explorer answer.
Publish one link for each gap, as the contract hold view already does.
A hold without gaps keeps one link.

An individual link can still exceed the answer limit.
Publish an incomplete row with a snapshot-scoped detail reference.
Page its complete JSON text through the shared finding-detail paginator.
Keep the 16 KiB answer limit and the list continuation.

Do not raise the limit or discard evidence.
The detail reference uses the same filters as the list.
`tests/test_explorer_contract_basis.py` checks both large gap lists and indivisible values.
