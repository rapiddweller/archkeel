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

<!-- Keep the answer labels and separators. Replace each placeholder. Either yes blocks the PR gate. -->

**Does a collector rebuild work of a compiler, type checker or interpreter?**
- Q1: <yes/no> | <evidence>
  <!-- For each changed production crate under src/engine/collection, add a line in the
       form below. Cite an added line or a deleted line in the base. Repeat for distinct
       capabilities. Remove this example if there is no collection change.
       Name the pinned tool and API or existing internal operation. Give a real probe
       location and output or gap. Name reused or deleted work and explain any growth. -->
- Tool: `<path:line>` | <provider and API> | <probe-path:line observed result> | <reuse, deletion or gap>

**Does Eval, Model, Facts, Contract, Report, Core, Store or a user interface decide something for one language?**
- Q2: <yes/no> | <evidence>
  <!-- For each new field and function in changed source in these areas,
       explain what it means for the other languages.
       Cite each line listed by the gate as `path:line` and explain why it belongs in that area. -->

## Counter-examples for a PASS

Needed when the change can move a rule result to PASS, or removes a gap, an edge or a scanned file
(see [CONTRIBUTING.md](../CONTRIBUTING.md#counter-examples-for-a-pass)).
List each counter-example, the probe file that holds it, the proof that it runs, and its result (UNKNOWN or FAIL).
Write "none: the change cannot enable a PASS" and say why, when that is true.

## Verification

LOCAL VERIFIED:
- 

CI-ONLY:
- 

Not done yet:
- 

## Decision records

- AD-<n>: <link, or "none: no change in behaviour">
- Owner approval, when the PR adds a workflow file or deletes a whole feature:
