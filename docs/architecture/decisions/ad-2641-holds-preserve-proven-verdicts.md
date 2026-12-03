# AD-2641: Holds preserve proven verdicts

## System scope

A part without scope cannot prove PASS or CONDITIONAL PASS. Eval gives the
part UNKNOWN and uses that result in the system verdict. A proved FAIL still
wins. An UNKNOWN rule can still have complete scope.

The system frame supplies the missing-scope reason. A part that already
reports UNKNOWN must still explain its own verdict. Keeping the reported
PASS until after the fold would let the system claim a proof it lacks.
The eval and system frame tests cover both verdicts with missing scope.
