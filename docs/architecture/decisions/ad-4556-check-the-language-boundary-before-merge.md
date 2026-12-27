# AD-4556: Check the language boundary before merge

Status: Proposal

The owner requires a language boundary review on every PR. Written instructions and the local hook missed changes.

The required `PR gate` checks the author's evidence and records the independent reviewer's own answers.
It reads the current PR text through the GitHub API on each attempt and checks the diff of the test merge.
Manual runs report a separate check, so they cannot replace the required result.
The reviewer line must name the exact head commit. Every new head needs confirmation, including a merge of `main`.
The line records an attestation; the gate does not authenticate the reviewer from the PR text.

This is a process check. It looks for visible language markers on new decision lines.
It cannot see a rebuilt type rule without a language marker or determine what a new field means.
The independent reviewer reads those changes and answers both questions.

The [language cleanup](https://github.com/rapiddweller/archkeel/issues/3242) removes Eval's Facts
`Language` grant and adds "Deciding by a source language." to `forbidden_responsibilities` in Eval,
Model and Facts. The contract refuses use of language types where it grants no access.
The PR check catches visible decisions that do not need a type grant, such as a file suffix test.
The contract remains the authority. The PR check neither replaces it nor clears existing findings.

`tests/test_language_boundary.py` checks missing evidence, new language decisions, moved lines and API failures.
