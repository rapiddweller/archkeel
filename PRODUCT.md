# What ArchKeel is for

A developer should be able to answer “May I call this method from here?” before writing the
call. An architect should be able to see which change crossed a boundary and why. A coding
agent needs the same answer, with the contract clause and the source location.

ArchKeel uses static evidence to explain structure, compare changes and enforce explicit
architecture contracts. It does not try to predict every runtime path.

## Three questions for product review

These are acceptance criteria for the product. They do not promise that every current
command implements each case. See the [CLI reference](docs/reference.md) for available operations.

| Question | What the user needs |
| --- | --- |
| Understand — what is here? | Start in [Explore](docs/explorer.md) without a contract. Follow a dependency to its written site and inspect the target, alternatives and limits of the evidence. |
| Compare — what changed? | See the earlier and later evidence side by side. Tell a code change from a change in rules, coverage, engine or available evidence. |
| Enforce — is it allowed? | In Design, name the owner, interface and permitted use. On verification, trace the result to the applicable rule and evidence. Without a rule there is no compliance claim. |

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
  require no contract maintenance. See the [current limit on reuse](ARCHITECTURE.md#the-137-line-counterexample).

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
