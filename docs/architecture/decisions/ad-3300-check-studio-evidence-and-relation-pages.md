# AD-3300: Check Studio evidence and relation pages

Studio uses the Architecture Client to check relation and evidence replies.
The client rejects a relation outside the requested endpoint, direction or kind.
It checks page cursors and duplicate relation IDs.
An unlinked-call scope includes descendants, so it checks the call kind and
missing target instead of requiring the selected element as the source.

The client checks the requested relation ID in an evidence reply. It checks the
evidence page length, totals and cursor against the requested page.
The source decoder checks the requested start and limit. It rejects duplicate
truncation markers. An omitted truncation list still means unknown.

The browser tests in `tests/test_explorer_target_browser.py` and
`tests/test_explorer_storyboard_browser.py` check valid and invalid replies.
The client cannot bind a source reply to its opaque reference: the server owns
that mapping and checks the source digest.
