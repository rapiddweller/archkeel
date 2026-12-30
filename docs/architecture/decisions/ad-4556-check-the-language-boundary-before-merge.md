# AD-4556: Check the language boundary before merge

Status: Proposal

The owner requires a language boundary review on every PR. Written instructions and the local hook missed changes.

The required `PR gate` checks the author's answers and evidence.
It reads the current PR text through the GitHub API on each attempt and checks the diff of the test merge.
Manual runs report a separate check, so they cannot replace the required result.
The PR text has no reviewer line. The gate cannot authenticate it, and each push makes it invalid.

This is a process check. It looks for visible language markers on new decision lines.
It cannot see a rebuilt type rule without a language marker or determine what a new field means.
The independent reviewer reads those changes and answers the [four review questions](../../../.github/pull_request_template.md#language-boundary).

The [language cleanup](https://github.com/rapiddweller/archkeel/issues/3242) removes Eval's Facts
`Language` grant and adds "Deciding by a source language." to `forbidden_responsibilities` in Eval,
Model and Facts. The contract refuses use of language types where it grants no access.
The PR check catches visible decisions that do not need a type grant, such as a file suffix test.
The contract remains the authority. The PR check neither replaces it nor clears existing findings.

Keep Q1–Q4, provider probes, exact-head replay and PR metadata in CI. Use ArchKeel
contracts for semantic decisions backed by provider facts. Do not add a second
lexer or grammar to the diff check. Before retiring a marker, replay both sides:
a shared branch on a file suffix must still be detected, including after a comment,
and a neutral JSON byte count must remain legal. Compare paths, locations and
verdicts on the same inputs. Missing coverage remains open for independent review.
See the [PR handoff](../../../.github/AGENTS.md#pr-handoff).

`tests/test_language_boundary.py` checks missing evidence, new language decisions, moved lines and API failures.

## Collector review

The owner requires a tool check before implementation, irrespective of the line budget.
Use the [PR template](../../../.github/pull_request_template.md#language-boundary).
Cite a changed line per production crate in Collection. For a deletion cite its base line.
Start the observation with `probe-path:line` followed by the result. The gate checks diff
coverage and confirms that the referenced line is nonblank in a tracked text file of the tested
merge. Keep a reproducer in the repository for an external example. The Replay row binds
the counter-example to the current PR head. The reviewer verifies its actual result. The
gate cannot authenticate the reviewer or establish the meaning of a referenced line.
For more than 150 added production lines in Collection the gate checks PR commits for
`Scout: #<issue>`. The reviewer opens the issue and checks the search and alternatives.

The independent reviewer traces a real example from the pinned provider through Facts and
Model to its consumer. Verify the raw output, source span, request options and gaps. Compare
the result with the provider disabled or its evidence missing. A proven violation remains
a violation. Without evidence required for a PASS, Eval must report UNKNOWN.

Reject a second parser or resolver, a second spelling-specific fix, or repeated collection
with identical inputs. Check the existing selection-size report and the cost of each new
tool invocation. For reuse, compare both a matching request and a request that changes the
scope or tool inputs. Preserve the differences in the [store comparison](../performance.md).
Reviewers replay rejected examples on the current head. A self-attestation cannot clear a finding.

For a successful PR test job that ran Base checks, the PR gate compares its `selfcheck-frame`
with the CI artifact for the first parent of the tested merge. Growth is a review warning.
The binding maxima stay in Eval. A missing or expired artifact leaves the comparison incomplete.
A missing or incompatible comparison blocks the ready gate. A budget change alone keeps
the same measurement comparable. The new limit determines headroom. The base artifact
comes from the push of the exact first parent even if an unrelated wheel job failed.
If it expired, rerun the base CI to restore the artifact before retrying the PR gate.
For a draft, run the same comparison on the two verified frames.
Use the actual self-check exit status and log path.

```sh
PYTHONPATH=src python3 tools/self_check_summary.py --status "$status" --log "$log" \
  --repo . --base-sha "$base" --head-sha "$head" \
  --base-result "$base_frame" --result "$head_frame"
```
