# AD-4102: Page oversized finding details

## Decision

The findings list returns one row for each stored finding, in the stored order.
Each row has a `finding_row` key that is stable within the snapshot.
The key does not replace the finding ID that Eval published. That ID can be null.

An oversized finding is a partial row with `detail_truncated: true`.
Its list fields are empty. The row reports the original list counts when those lists exist.
Long summary fields are shortened or omitted and named in `summary_truncated_fields`.
Call `findings` with `detail_row` set to `finding_row`, and use the same snapshot.
Follow `next_cursor` as `detail_cursor`. Join the `text` values in order and decode the JSON.
The detail includes every published field and the snapshot source references.
Each list or detail response remains within 16 KiB.

## Reason

A single large finding previously stopped the list. Later findings were not reachable through HTTP or MCP.
The separate detail cursor lets a caller inspect one finding without blocking the list or changing its count.
The Explorer projects stored evidence. Eval remains the owner of the finding and its ID.

## Alternatives and limits

Raising the byte limit does not bound larger findings. Dropping evidence would hide it.
The verification endpoint already splits rows, but its cursor addresses several result streams together.
The detail cursor addresses one stored finding and is bound to the snapshot and row.
Studio loads all detail parts after one request from the user. It shows guidance and source links.
The user can open the complete JSON when needed.

## Checks

`tests/test_explorer_finding_pages.py` checks list order, counts, detail reconstruction, cursor scope and HTTP/MCP parity.
