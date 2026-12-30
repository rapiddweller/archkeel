<!-- Write in Simplified Technical English. Plain words. Define each technical term once, in one line.
     The owner rule: a PR without "## Explained simply" is not merged. Delete these comments before you submit. -->

## Explained simply

A reader who is not an expert must understand this section. Use real code lines, commands, outputs and numbers.

### 1. Why

What problem does this solve, and for whom?
Example: `A user who renames a Python import alias gets a wrong "no dependency" PASS. The check misses the new name.`

### 2. How it is used

Who or what uses the change, and how? Name the command, query, screen or rule.
Example: `A user runs archkeel check . and reads the verdict for rule PY-IMPORTS.`

### 3. Before

One example input, and the output that the old code gave.
Example: `import a.b as c  ->  UNKNOWN (alias not resolved)`

### 4. After

The same input, and the new output.
Example: `import a.b as c  ->  FAIL, edge app -> a.b at line 1`

### 5. What changes and what does not

What is better? Give a measurement when you can. State what does NOT change.
Example: `Warm scan of project X: 12.4 s -> 8.1 s (median of 3). Verdicts of all other rules stay the same.`

## Cause and owner

- Actual cause:
- Owning module, and the existing interface that you use:
- Does the architecture become simpler or more complex?
- Do the owner decisions and the seven guarantees stay true?

## Language boundary

<!-- Apply Q1–Q4 across the whole diff, including moves and shared helpers.
     Name the existing provider and one real caller. For Q2, explain why adding a
     language would leave shared decisions unchanged. For Q3, give two outcomes
     that depend on the missing fact, or stop the proof. Keep useful observations.
     For growth, cite the affected selection delta and work removed or justified.
     Collector changes also need Tool and Replay below. -->

**Q1. Does this rebuild a provider capability or collect the same observation twice for identical inputs?**
- Q1: <yes/no> | <existing provider or operation and what was removed>

**Q2. Does this add a language decision outside its collector or another special case for the same problem?**
- Q2: <yes/no> | <cite each flagged path:line in backticks and explain its owner>

**Q3. Does this extend a proof beyond the contract's PASS claim (AD-4107)?**
- Q3: <yes/no> | <claim and effect of missing evidence>

**Q4. Is there measurable user benefit or pure deletion?**
- Q4: <yes/no> | <correct verdict, definition, caller, time, memory, deleted work or a verified documentation correction>

<!-- For production source changes in Collection, cite a changed line per production crate (base line for deletion).
     Use tracked probe files in the tested merge. For external projects cite a local
     reproducer. Have an independent reviewer replay a counter-example on the exact
     PR head. Record the observed result. Remove both rows for other changes. -->
- Tool: `<path:line>` | <pinned provider and API> | <probe-path:line observed result> | <reuse, deletion or gap>
- Replay: <full PR head SHA> | <test-path:line counter-example and observed result>

## Counter-examples for a PASS

Needed when the change can move a rule result to PASS, or removes a gap, an edge or a scanned file
(see [CONTRIBUTING.md](../CONTRIBUTING.md#counter-examples-for-a-pass)).
List each counter-example, the probe file that holds it, the proof that it runs, and its result (UNKNOWN or FAIL).
Write "none: the change cannot enable a PASS" and say why, when that is true.

## Verification

<!-- For CI or test cost changes, identify the affected job, expected impact
     and before/after runs. The full PR budget is 15 minutes under .github/AGENTS.md.
     Keep the same test inventory and assertions. -->

LOCAL VERIFIED:
- 

CI-ONLY:
- 

Not done yet:
<!-- For blocked drafts, list: last reproduced error | next step | owner | missing decision -->
- 

## Integration evidence

<!-- Follow .github/AGENTS.md#pr-handoff. Refresh after each push. -->
- Base and head SHAs, owner of the next action:
- New or worsened findings, separate baseline issue and reproducer:
- Link to independent exact-head replay and selection comparison where required (evidence only):
- PR run, queue-inclusive time, final job ID and Macroscope results after CI:
- Ordinary or protected path, affected files and outstanding owner decision:

## Decision records

- AD-<n>: <link, or "none: no change in behaviour">
- Owner approval, when the PR adds a workflow file or deletes a whole feature:
