# AD-2580: Write system verdicts directly from eval

The system join reads part verdicts as `eval::Conformity` and writes the verdicts
that `decide_system` returns. This follows
[AD-2260](ad-2260-doors-and-windows-the-one-model.md), rule 13.

The join needs no conversion from the report. That conversion belongs to
single-run report rendering. Keep the system frame schema and status words unchanged.

The system tests check the aggregate and part verdicts. The frame schema test checks
that the same types still give the same schema.
