# AD-4054 Carry site diagnoses without changing holds

**Status.** Accepted. For Python, [AD-4522](ad-4522-hold-python-module-dependencies-for-open-call-names.md) replaces the resolver. The site reason now states what Pyrefly found.
A write, an escape or library integrity no longer holds a site.

**Reason.** A generic hold did not explain where Python stopped resolving
a member or call (#2612). Model dropped the producer reason at the site.
The scope visitor also treated `elif` and `while` tests differently from `if`.

**Architect decision.** Model reads `CallData.reason` and `ReferenceData.reason`
from FACTS. It publishes `SymbolEdge.reason` as optional text. Eval reads this
field only to explain an undecided site. These are the three approved reads.

**Decision.** Python returns the stop from the existing resolver. The same
visitor checks terminal mapping reads in all three tests. A write, an escape
or missing library integrity still blocks the corresponding proof.

Eval selects the hold from the relationship and its resolution. It appends
the producer text to the site's reason after that decision. Report uses the
same category prefix as for gaps. The group count and label exclude the detail.
Missing text leaves the category alone. A second fact that shares evidence
retains its hold. It does not inherit another fact's diagnosis.

**Checks.** `test_cli_python_mapping_access.py` checks allowed and denied
siblings, escapes and library writes. The Eval test checks absent text.
The Report test checks distinct detail under one category, including a colon.
