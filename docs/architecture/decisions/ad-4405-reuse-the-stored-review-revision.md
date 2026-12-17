# AD-4405 Reuse the stored review revision for one snapshot

Each relationship review asked SQLite to read the full frame for three
fields. The frame cannot change during a snapshot lease. The live contract
and source files can change between requests.

Keep the contract revision, Git head and mode in `EngineeringPages`.
The existing projection cache selects these pages by file generation.
Read the fields under the page lock. Keep missing fields unknown.
Do not cache the response, live documents or freshness. A cached grant
can become invalid after a contract edit.

`test_explorer_review_contract_integrity.py` blocks a second frame read.
It then changes the live contract response and checks that invalid
documents cannot supply a grant. A new snapshot gets its own projection.
