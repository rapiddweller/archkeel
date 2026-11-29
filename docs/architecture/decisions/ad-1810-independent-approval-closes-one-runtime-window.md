# AD-1810: Independent approval closes one runtime window

Status: accepted design (owner decision D2=A). The CI producer requires separate approval.

## Contract and scope

Reuse `declarations.trojan_horse_reach` with `user_code: true` and the existing
`user_code_outside_product` premise. The entry ID identifies the approved assumption. A closure
needs a typed Python `eval` or `exec` site, the existing scope and statement hash, and exactly
one match. A line hint cannot resolve an ambiguous match. The scanner must still accept the
declaration. For example, a shared namespace or a write to the import system contradicts it.

The approval also binds the observed file path. The declaration binds the module, scope, statement
hash and rationale. The contract digest includes the named premise and its rationale.

Not closable yet: loaders, computed keys, reflective writes, outside writers, Dart mirrors
and isolates, Rust runtime dispatch, and other runtime hazards. General reach declarations can
leave effects unknown. They have no approved closure rule in this slice. A frame premise alone
cannot close a site. These windows stay UNKNOWN.

## Approval input

The caller supplies `--window-approvals FILE` and `--window-approvals-sha256 HEX` together.
The SHA-256 comes from a trusted channel outside the repository. The core hashes the bytes it
parses. The scanned repository cannot select the file or its digest through its contract or
configuration. This is a caller trust boundary. An untrusted file and a digest from the same
untrusted source provide no approval.

The JSON document has an `approvals` array. Each row has `site`, `pr`, `author`, and `reviewer`.
Copy `site` from the finding's `approval` field. It holds `entry_digest`, `contract_path`, `path`,
`kind`, `source_digest`, and `commit`. `kind` is the typed form `eval` or `exec`. `pr`, `author`
and `reviewer` are positive GitHub numeric IDs. Author and reviewer must differ.

The entry digest is SHA-256 of `archkeel-window-v1:<contract SHA-256>:<entry ID>` in UTF-8.
This binds the exact contract bytes and selects one entry. Any contract edit, including a
premise edit, requires new approval. The approval applies only to the clean, exact Git commit
and source digest of its linked scan. The scan's source digest binds the inputs that the
collector read. A duplicate digest, missing or invalid evidence, widen, or contradiction closes
nothing. The core retains legacy door receipts.

Closed findings keep their site and carry `premise_id`. The acceptance row and affected passing
rows carry the same premise. The acceptance row is UNKNOWN while any window is open or the
inventory is incomplete. A proved violation still wins.

## CI proposal

Add a dedicated `window-approvals.yml` workflow with `workflow_dispatch` on protected `main`
and a single job, `verify_window_approvals`.
The existing `PR gate` checks a merge checkout; it must not issue trusted approval evidence.
The new job uses `contents: read` and `pull-requests: read`. It uses the job token to read PR
metadata and `GET /repos/{owner}/{repo}/pulls/{number}/reviews`. It does not run code from the PR.

1. Require the workflow ref and expected PR base to be protected `main`. Pin the base and PR head.
2. Read `CODEOWNERS` at the protected base, never from the PR. Require explicit user owners for
   eligible contract paths. Treat unsupported ownership patterns as no approval.
3. Require a current `APPROVED` review on the exact head from an effective owner of the contract
   file. Use each reviewer's latest decisive state. Reject dismissed or superseded approvals.
4. Read PR commits and their changed paths through the GitHub API. For commits that change the
   contract, require a verified GitHub signature whose signer and author IDs match the PR author.
   Reject self-approval and ambiguous attribution.
5. Use the trusted base scanner on the clean Python head as data. Bind the contract bytes,
   window path and kind, source digest, and exact PR head. Check that the PR head is still current.
6. Write the JSON and its SHA-256 to the runner's temporary directory. Run the trusted scanner
   again in that job with the file and the digest as explicit arguments. Publish the evidence
   with the job result. An artifact from a PR job cannot approve windows.

ArchKeel has no `CODEOWNERS` file at the protected base. The lead must approve the new workflow,
the explicit owner handles and the protected artifact handoff. Until then use fixture evidence
only. A changed head, including a squash merge, needs new evidence.
