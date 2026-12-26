# AD-4454: Budget evidence collection by consumer and cost

**Status.** Owner decision. Alexander Kell, 20 December 2026. Amends
[AD-4406](ad-4406-measure-deeply-govern-structurally-prove-selectively.md).

## Decision

AD-4406 says that a collector extracts all useful evidence that its technology can reasonably
supply. Unlimited collection costs time, memory and store space. This decision adds a budget.

### A. Three axes, three owners

| Axis | Owner | Question |
|---|---|---|
| Stage | The request | What do we collect now? |
| Governance | The contract | What do we govern? |
| Proof | Eval | What do we prove? |

The contract does not limit observation. The time budget does.

### B. Budget rule

A collector capability needs all three items:

1. One consumer that exists today. It is a rule, a Studio view or an MCP tool. Name it with a file or
   an issue.
2. A measured cost on the ArchKeel repository: seconds, peak RSS and store bytes.
3. A stage.

Stage 1 (open) holds only what the first answer needs. Collect all other evidence on request or in
the background. "Future capability" is not a consumer.

This narrows the section "Collector and Eval" of AD-4406. Exploration, visualization, impact
analysis, discovery or quality analysis justify a capability only through a consumer that exists today.

Example (invented numbers). A collector adds a table of string-literal comparisons. Consumer: a
Studio view that exists and is named by its file. Cost on ArchKeel: 1.2 s, 40 MB peak RSS, 3 MB
store. Stage: 2, on request. Without such a view, rule or tool, the capability waits.

### C. Default

The syntax inventory is the default. Compiler and semantic analysis run on an explicit request.
In Python Verification, Pyrefly always runs alongside the remaining collection after parsing (AD-4407).

### D. Proof asymmetry

- An observed lower bound can prove FAIL.
- PASS needs complete coverage of the rule scope.
- A gap that can change the verdict gives UNKNOWN.
- A gap that is not reported is a defect.

Example. A rule allows at most 100 call sites. The collector finds 150 and misses some files. The
result is FAIL, because 150 is a lower bound. Now the collector finds 40 and one file in scope is
unread. The result is UNKNOWN, because the unread file can add more than 60.

### E. No control-flow or data-flow category

AD-4406 lists six categories and none for control flow or data flow. This decision confirms that.
Add no new category. Show a nonbinding result with the existing contract mode.

## Process

The full implementation review precedes release 5.0. Release requires the
owner-approved architecture criteria in #2632 section B to pass on the
release candidate. Record the revision, commands and results. An unmeasured
criterion remains open. Review the following areas:

- collectors coupled to rules
- discarded evidence
- reconstructed semantics
- over-precise Eval
- observations turned into obligations
- gaps that affect unrelated rules
- compiler replacements
- removable complexity
- obscured ownership
- cost of new rules and languages

Apply the A/B/C classification ("Before extending language analysis" in AD-4406) to new work
and to existing code in the approved review scope.

## Limit

This decision adds no code, test, contract or workflow change. Record the consumer, cost and stage
for each capability under review.
