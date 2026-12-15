# AD-4002: Review questions lead to evidence in Studio

Status: proposed with #2769, #2770, #2771, #2772, #2773 and #2774.

## Decision

AD-4003 moves the 24 prompts into the shared Explorer query. Each prompt points to one
primary view and an experiment that could disprove a suspicion. Match related
checks by the rule kind published by Eval. One check may help answer several
questions. Only the original check has a verdict.

Reuse the workspace for verification pages, the Atlas snapshot for directed
imports, Search and Inspector for source and callers, and checked story steps
for transitions. Keep the two source selections independent in Compare.
Use the existing map metrics in Atlas. No view infers who wrote the code.
A separate scoring engine would repeat Eval policy and count the same evidence
several times. A single flat list would hide the direction of dependencies
and the context of calls.

## Limits and checks

One recorded call does not establish frequency or runtime order. A public
symbol can have users outside the scan. Show missing evidence and lower bounds.
Keep pasted excerpts and optional Stryker data in the current browser panel.
The report revision remains unverified even for an exact path match.

Browser tests exercise a real cycle, an unowned discovery, a failed request,
a stale source, a repeated story step and absent mutation results. Inspect
the repository's report-html story at the Python to Rust transition.
See AD-4001 for the selection and paging contract.
