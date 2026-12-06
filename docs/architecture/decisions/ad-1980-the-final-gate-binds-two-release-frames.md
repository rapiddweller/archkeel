# AD-1980: The final gate binds two release frames

Status: superseded by [AD-2260](ad-2260-doors-and-windows-the-one-model.md): release condition A, the trusted-base comparison and the two-frame approval gate are deleted. Earlier status: proposed. Implements M0.2 and M5.2 for the final 5.0.0 tag (#2301).

## Decision

Install the candidate Linux wheel and read its core on ArchKeel self and DATAMIMIC CE.
The gate must receive the wheel hash from the downloaded artifact, the two candidate commits, and both trusted base commits.
The release workflow reads the owner-approved bases from these repository variables:

| Frame | Repository variable | Trusted base |
| --- | --- | --- |
| ArchKeel self | `ARCHKEEL_5_TRUSTED_BASE` | `2b508086bbf89b3d965c7a282975298325b8b399` |
| DATAMIMIC CE | `ARCHKEEL_5_CE_TRUSTED_BASE` | `0da999a4e8a2b1ceeee99320d41054505661033d` |

Neither variable has a default. Advance a base only after the owner reviews a required rule change.
The owner also sets `ARCHKEEL_5_CE_COMMIT` and provides `DATAMIMIC_CE_READ_TOKEN` for a read-only checkout.

Use fresh Git worktrees as in [AD-1950](ad-1950-release-compares-claims-against-a-trusted-base.md).
The self run permits compiler builds. The CE run does not.
Keep the Git revision, contract and configuration hashes, scan roots, launch and toolchain.
Publish each rule row, verdict counts, refusal details, premise IDs and the same wheel hash in both reports.

Fail on a refusal, FAIL, undecided door, incomplete window inventory, or new open window under
[AD-2030](ad-2030-the-final-release-keeps-the-window-inventory-and-rejects-new-windows.md).
The release report keeps old open windows, changes on known pairs, and new pairs without rule effect.
The trusted base pins required rule IDs, kinds and definitions. The gate refuses removal or a definition change.
The gate never changes a core verdict or uses an approval to decide an open window.

## Approvals

The release authority supplies `ARCHKEEL_5_APPROVALS` outside both scanned trees.
It records reviews from code owners and identifies the person who authored each claim.
The gate checks that the author and reviewer differ and that the reviewed digest still matches.
The digest binds the claim contents to the candidate commit, scope, launch, toolchain and contract inputs.
A widened claim needs a fresh approval. An old approval does not cover it.
The gate also requires the core's own window decision before it can treat a window as approved.

The approval file maps IDs from `approval_requirements` to `digest`, `author` and `reviewer`.
The release authority authenticates the author and code owner. The gate does not treat names in the scanned contract as authentication.

## Rehearsal

```sh
uv run --locked python -m tools.release_system gate "$WHEEL" "$SELF_COMMIT" \
  --wheel-sha256 "$WHEEL_SHA256" --trusted-base "$SELF_BASE" \
  --ce-root "$CE" --ce-commit "$CE_COMMIT" --ce-trusted-base "$CE_BASE" \
  --approvals "$APPROVALS" --output "$EVIDENCE"
```

Use `{}` as the approval file for a rehearsal with no approvals.
Use an empty output directory for each run.
A blocked run still writes `self.json`, `ce.json` and `backlog.json` when the wheel and input file are valid.
The backlog groups findings by rule and diagnosis. A window can hold more than one rule.
The hosted release uploads this evidence before publication. A blocked gate stops publication.

## Limits

EE is outside the scope of 5.0. Tests cover a swapped wheel, a deleted required rule, a fresh UNKNOWN, stale approval, a widened claim and a foreign base.
