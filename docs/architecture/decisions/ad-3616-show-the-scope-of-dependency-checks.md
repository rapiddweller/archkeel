# AD-3616 Show the scope of dependency checks

A responsibility describes intent. No Marker 6 field links its text to a rule.
Do not infer that link from the wording or assign a verdict to a sentence.

For a component or pair, relationship_review shows the selected design intent.
It lists forbidden_dependency selectors for the contract and their stored Eval status.
A missing status means that no result is available. The response budget applies to both lists.
Read contract_read for omitted declarations and rules for the verdicts.

A direct import ban can fail for a projection that imports an IO module.
The same rule can pass for a projection that calls an allowed port which reads files.
It can also pass for a pure function. An indirect import check follows import chains.
It cannot prove which effect a call has.

Give a projection its own component to restrict its cross-component grants.
Grant only the required query operations. Inspect granted_operation on each observed access.
An omitted grant can prohibit a call across components under complete_requires.
This does not restrict calls between functions of one component or prove purity.
Do not ban a whole dependency to simulate an effect restriction.

The three cases run in test_explorer_review_contract_integrity.py (#2616).

Within a component, an access without Eval evidence stays undecided in the review.
The component boundary alone supplies no grant or proof of a responsibility.
