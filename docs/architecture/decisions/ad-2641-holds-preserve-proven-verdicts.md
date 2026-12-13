# AD-2641: Holds preserve proven verdicts

## Run inputs

The core passes each missing input to eval with its own reason. Eval keeps
the order FAIL, UNKNOWN, CONDITIONAL PASS, PASS. Report writes the result
and its evidence. One gap on the whole contract hid every rule result.

| Input | Effect |
|---|---|
| Unverified producer | The reply supplies no evidence. All rules that read it are UNKNOWN. |
| Unread base reply | The base comparison is UNKNOWN. Candidate rules still use their own evidence. |
| Unread provenance | The provenance check is UNKNOWN. Other hygiene checks and parsed contract rules can still run. |
| Implicit test exclusion | The source inventory is open. A rule cannot pass if the excluded modules meet its read set ([AD-2646](ad-2646-use-rule-read-sets-for-excluded-test-sources.md)). |

File size uses a separate inventory. Excluded tests do not hold that rule.
Eval keeps observed violations. It cannot prove that a public item has no
user or that a UML relationship is absent when the source inventory is open.
The excluded module identities constrain the affected rules. They supply no
dependency sites or symbols.

The existing Explorer fixture checks a violation in a hidden test and a
violation in a scanned file. It also checks the independent file size rule.
The base, check and UML fixtures distinguish missing evidence from evidence
that still proves a violation.

## System scope

A part without complete scope cannot prove PASS or CONDITIONAL PASS. Eval gives the
part UNKNOWN and uses that result in the system verdict. A proved FAIL still
wins. An UNKNOWN rule can still have complete scope.

The system frame supplies the missing-scope reason. A part that already
reports UNKNOWN must still explain its own verdict. Keeping the reported
PASS until after the fold would let the system claim a proof it lacks.
The eval and system frame tests cover both verdicts with missing scope.

## Shell vocabulary

The shell checks its supported verdict words at import. The frame schema
must have exactly those words. Accepting extra words would make a newer
core appear usable until it returned a verdict the shell cannot handle.
The run and rule readers share one enum. The vocabulary test adds and
removes words and checks that the shell refuses to start.
