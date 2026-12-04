# AD-3039: Report uses Eval's reference gap counts

Status: accepted. Applies [AD-2260](ad-2260-doors-and-windows-the-one-model.md).

Eval supplies the kept pair count and the stated-effect gap count with each outcome.
Report uses those counts for the existing explanation of a PASS beyond the reference engine.
The count includes gap records, even when two records name the same module pair.

Report does not call Eval's internal pair classification. Keep the existing report text and Frame fields.
