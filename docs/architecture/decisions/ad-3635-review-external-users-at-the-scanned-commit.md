# AD-3635 Review external users at the scanned commit

AD-3632 records six Studio users. A declaration gives no proof of review.
This decision extends AD-2665 only for a named user of an `unused_public` rule.

Use independent GitHub governance and set `ARCHKEEL_GITHUB_PR` to the pull request number.
The branch must require approval. A human with write access or higher must approve
the exact head. The reviewer must differ from the pull request author.
Include one line per entry in the unedited approval body.

```text
ArchKeel-External-User: <digest>
```

Start with the UTF-8 bytes of `ArchKeel-External-User/v1`. Append the full Git commit ID,
rule ID, symbol, consumer and rationale in that order. Prefix each field with its
decimal UTF-8 byte count and a colon. Use the lowercase hexadecimal SHA-256 of those bytes.

Every linked part must use the same clean checkout and contract nodes.
Eval uses a review only when no observed user proves the selected name has a user.
The result can be CONDITIONAL PASS. A violation or missing evidence still takes priority.
Owner comments, window approvals and reviews at other commits cannot authorize an external user.
A joined scan accepts only independent reviews, including for windows.
All parts must have the same clean checkout and contract nodes.
A repeated window ID stops the join. A repeated operation key or an ambiguous witness
prevents approval across the full inventory. Each unapproved window fails WINDOWS-ACCEPTED.

The frame records the symbol, digest, commit and reviewer. Release validation binds the
reviewed symbol, consumer and rationale to the rule and commit in the pinned checkout. It trusts the candidate core for review identity.
The GitHub review tests, mixed Python and Rust test in `eval/src/premises.rs` and
`tests/test_cli_text_premises.py` check these limits.
