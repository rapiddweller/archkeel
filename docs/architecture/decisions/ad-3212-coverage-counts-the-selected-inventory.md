# AD-3212: Coverage counts the selected inventory

`Coverage::of` marks a scope complete only when the selected, read and parsed counts agree
and no gap exists. A count mismatch without a gap is partial, not evidence of completeness.
Store still rejects incomplete coverage that has no gap and checks all counts independently.

Dart parts count as parsed files but not as modules. Dart preserves the survey's coverage
when it adds the part count to the assembled reply. Python uses the shared constructor
instead of repeating its completeness rule.

Ignoring the mismatch would make the constructor claim completeness without the inventory.
Making Store accept a missing gap would hide missing evidence. Neither is acceptable.
An empty selected inventory remains complete under the existing rule; scope selection and
its validity remain separate responsibilities.

The FACTS coverage test checks complete, incomplete, gap and invalid count cases. The Wire
stream test checks an unparsed selected file. The Collect Dart part test checks Store admission.
