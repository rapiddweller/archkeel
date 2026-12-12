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

Eval also supplies one scope result for the system. The frame projects its
`scope` text and `system.scope_complete` flag from that result. An UNKNOWN rule
can have complete scope. The rule keeps its reason in its own row. Putting that
reason in `scope` too made the two scope fields disagree. The system tests
check an UNKNOWN rule in complete scope and the first reason in open scope.

The frame schema uses eval's `Conformity` for its run and rule verdicts. The
shell reads the words from this definition. The separate Rust indirect-call
inventory records sites and coverage. It has no verdict. The Rust callback
and coverage tests read the inventory. The window rule still decides whether
the compiled sites violate the contract.

The core calls eval for the ordinary rules, UML target, built-in rules and
run. It supplies named gaps, including the reason for an empty contract.
The report receives the finished results. It no longer needs to build rows
before eval can decide the run.

The model assigns import sites to components and relates them to grants
and public entries. It also supplies the bound UML target, observed symbols
and edges, and coverage. Eval uses those facts for each dependency site
and UML comparison. An absent edge can fail the UML comparison only when
coverage proves that the written inventory is complete.
