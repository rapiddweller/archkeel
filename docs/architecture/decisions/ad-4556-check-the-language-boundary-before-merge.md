# AD-4556: Check the language boundary before merge

Status: Proposal

The owner requires a language boundary review on every PR. Written instructions and the local hook missed changes.

The required `PR gate` checks the author's answers and evidence.
It reads the current PR text through the GitHub API on each attempt and checks the diff of the test merge.
Manual runs report a separate check, so they cannot replace the required result.
The PR text has no reviewer line. The gate cannot authenticate it, and each push makes it invalid.

This is a process check. It looks for visible language markers on new decision lines.
It cannot see a rebuilt type rule without a language marker or determine what a new field means.
The independent reviewer reads those changes and answers both questions.

The [language cleanup](https://github.com/rapiddweller/archkeel/issues/3242) removes Eval's Facts
`Language` grant and adds "Deciding by a source language." to `forbidden_responsibilities` in Eval,
Model and Facts. The contract refuses use of language types where it grants no access.
The PR check catches visible decisions that do not need a type grant, such as a file suffix test.
The contract remains the authority. The PR check neither replaces it nor clears existing findings.

`tests/test_language_boundary.py` checks missing evidence, new language decisions, moved lines and API failures.

## Collector review

The owner requires a tool check before implementation, irrespective of the line budget.
Use the [PR template](../../../.github/pull_request_template.md#language-boundary).
Cite a changed line per production crate in Collection. For a deletion cite its base line.
Start the observation with `probe-path:line` followed by the result. The gate checks diff
coverage and the presence of a probe location. A reviewer must verify the example and result.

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
For a draft or an unavailable report, run the same comparison on the two verified frames.
Use the actual self-check exit status and log path.

```sh
PYTHONPATH=src python3 tools/self_check_summary.py --status "$status" --log "$log" \
  --repo . --base-sha "$base" --head-sha "$head" \
  --base-result "$base_frame" --result "$head_frame"
```
