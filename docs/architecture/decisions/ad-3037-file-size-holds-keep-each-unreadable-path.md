# AD-3037: File size holds keep each unreadable path

Status: accepted. Extends [AD-1870](ad-1870-file-size-is-a-contract-rule.md).

Keep the listing error and a hold for each unreadable path. Keep each measured violation.
An incomplete listing does not prove that the selection is empty.

The Frame keeps the complete hold list. The report keeps the total and pages the holds, even beside FAIL.
One counterexample combines a partial listing, 24 unreadable paths, and an oversized file.
A scan with 101 unreadable paths checks that the report keeps the last path on its second page.
