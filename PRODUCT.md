# What ArchKeel is for

A developer should be able to answer “May I call this method from here?” before writing the
call. An architect should be able to see which change crossed a boundary and why. A coding
agent needs the same answer, with the contract clause and the source location.

ArchKeel uses static evidence to explain structure, compare changes and enforce explicit
architecture contracts. It does not try to predict every runtime path.

## Four questions for product review

These are acceptance criteria for the product. They do not promise that every current
command implements each case. See the [CLI reference](docs/reference.md) for available operations.

| Question | What the user needs |
| --- | --- |
| Understand — what is here? | Start in [Explore](docs/explorer.md) without a contract or optional compiler facts. Follow a dependency to its written site and inspect the target, alternatives and limits of the evidence. |
| Design — what should be allowed or required? | Name the owner, interface and permitted use. Review a proposed change and its impact before anyone authorizes the revision. |
| Compare — what changed? | See the earlier and later evidence side by side. Tell a code change from a change in rules, coverage, engine or available evidence. |
| Verify — does the code meet the contract? | Trace each result to the rule and its evidence. Enforcement uses the authorized revision. Without a rule there is no compliance claim. |

## Explain the decision in the user's words

Give each contract a short description of the responsibility it protects.
Name each rule in terms of the action and scope it checks. Keep stable IDs for
links and tools. A person should not need the ID to understand a result.

For example, show “Does Pricing offer calculate with the two promised parameters?”
before `S8-CONFORMITY`. Show the declaration, observed signature and source location.
If the file could not be read, name it and explain how to restore access.
Do not tell the user to implement a method until the evidence establishes it is missing.

Studio and an agent must be able to follow the same selection to the same evidence,
including the revision, coverage, failure reason or approved premise and next action.
The [decision model](ARCHITECTURE.md#keep-evidence-separate-from-policy) defines
which result applies. Clients use the shared rule description and result.

## Examples that should shape a change

- **Follow a call.** A compiler identifies the declaration of `Base.run` at a call to
  `x.run()`. A subclass can override it. Show the written call and the declaration.
  Leave the runtime target open. A rule about the written dependency can still be decidable.
- **Review a patch.** Moving a call down one line by inserting a comment adds no violation.
  Adding a second identical forbidden call adds one. If six violations disappear and two
  appear, show both new violations even though the total fell by four.
  Replacing one forbidden access with another also needs review at an unchanged
  total. Show what changed, including the previous and current target.
- **Review the evidence.** Distinguish new, existing, moved, changed, resolved and uncertain
  findings. Keep both locations when available. If a scan no longer covers the file or
  several matches are plausible, explain the uncertainty before claiming a resolution.
  These terms describe user questions, not a new wire format.
- **Change a rule.** Tightening a limit on the same snapshot should show the effect of
  the new rule. A refactoring inside a component that preserves its commitments should
  require no contract maintenance. See the [current limit on reuse](docs/evidence/architecture-baseline.md#the-137-line-counterexample).

## Product acceptance

Keep the existing Understand, Govern and Use targets. Compare is part of reviewing
a change across these workflows. These are targets, not measured results.

The goal is reached when this is true for Python, Rust, TypeScript, Java, Kotlin
and Dart without requiring the optional compiler evidence stage:

1. Understand
   - ArchKeel finds at least 95 % of the written definitions of a reference count.
   - Correct callers and time are not worse than Codebase Memory. This is the
     minimum for one part of the product, not the goal.
   - What stays open is stated with its place.
2. Govern
   - The core rules decide from the written code: allowed dependencies, public
     interfaces, layers, no cycles, size limits.
   - A PASS is true for what AD-4107 says that it claims.
   - For each unknown, show what is missing and which rule, if any, needs it.
     Distinguish a proved breach from missing proof. Show the next action and
     any approval the result depends on. See the [decision model](ARCHITECTURE.md#keep-evidence-separate-from-policy).
3. Use
   - A real project opens without configuration, and each step works: overview,
     search, relations, impact of a change, contract draft, check.
   - This is true in Studio for people and through MCP for agents.

Explore must be useful before anyone authorizes a project build. Show a written
site and its limits immediately. A verification rule can still need
[explicit compiler evidence](docs/reference.md#request-rust-compiler-facts) for PASS.

The baseline still uses the tools required by each provider and mode. For example,
Python verification uses Pyrefly. See [collection budgets](docs/architecture/decisions/ad-4454-budget-evidence-collection-by-consumer-and-cost.md).

## How to judge an improvement

1. **Trust the answer.** Prefer a visible gap to a false PASS. Keep identities, written
   sites and coverage when simplifying the implementation.
2. **Make the next change easier.** In a large project, start at a component, distinguish
   direct modules from descendants, follow a caller to source and return to the same
   scope. An agent should be able to retrieve the same evidence and permitted interface.
3. **Measure the cost.** Time the first useful definition, caller and actionable finding,
   then a repeated query and a contract edit. Record provider calls, peak memory and
   store size. Compare equivalent inputs and evidence, including gaps and verdicts.
   A faster empty result with less coverage fails that test.

These priorities guide product trade-offs. They do not authorize a new dependency,
a higher limit or a weaker gate.

See [architecture and ownership](ARCHITECTURE.md) and the
[guide to boundaries, interfaces and evidence](docs/architecture/boundaries-interfaces-evidence.md).
