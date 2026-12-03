# AD-2610: Eval owns rule verdicts

[AD-2260](ad-2260-doors-and-windows-the-one-model.md), rule 13, gives eval sole
authority over verdicts. The model issues coverage receipts. A receipt names
the model and rule it covers. Eval uses it to construct a PASS when there is no
violation. Eval also checks that a passing run has a receipt for each rule of
each model in its tree.

Eval applies tree holds and qualifies a passing rule when it uses an approved
window. It supplies the verdict and premise evidence for each rule. The run
uses the same results. The report writes them to the existing status, rule,
premise and gap fields. The HTML uses the status of the run and of each row.
