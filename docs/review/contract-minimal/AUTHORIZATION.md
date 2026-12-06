# AUTHORIZATION: can the protected Git review carry decision 3? (revision 5)

Revision 5: the authorization identity now includes the relative path of each node and so the directory ownership (section 4b). Revision 4: section 4b separates two identities (the authorization identity that the Git review binds and the document revision that the writer checks), as the owner asked. The grammar of marker 6 keeps `decided_by` (`architect` or `agent`, as today) and window approvals; rule 1 of section 5 is corrected: a role word is **not** proof. There is no `UNSUPPORTED` result: a contract without authorization is UNKNOWN (AD-3247).

Revision 3: C1 to C7 below are **required trust conditions**, not wishes. An authorization counts only when all seven hold; if one fails, Eval treats the authorization as absent and the result is UNKNOWN (missing evidence), never PASS. Role strings such as `decided_by` are no proof. This file describes what must hold. It **sets nothing** and changes no repository setting. Owner credentials and the trusted Gate must stay outside agent control (owner decision 3). The earlier text that said what "the owner sets" is now the table in section 5a.

REVIEW ONLY. Review artifact, not for merge.
Decision D (owner): an agent may design and edit contracts but must not authorize its own change. Authorization binds to a concrete contract **revision** and to an independently provable human decision. A `decided_by: architect` string is no proof. No new identity framework.
Tags: FACT (command output or file:line) / HYPOTHESIS / NOT VERIFIED. The GitHub facts were read on 2026-12-06 with `gh api` (read only).

## 1. Short answer

1. **The existing Git review can carry decision D, but it does not do so today.** The repository settings give an agent-only merge path: 0 required reviews, no code owners, no required signatures, admins not enforced.
2. FACT: Core already computes a **contract revision**: a SHA-256 over the ordered paths and file digests of all `.archkeel.json` files (`native/contract/src/policy/revision.rs`). It is content-only and independent of Git. Use it as the binding. A Git tree hash does not fit: the node files are spread over many folders, so no single Git tree holds them.
3. FACT: Eval **never applies** a window approval today. `match_window` ends in `HumanAuthorizationMissing` for every candidate (`native/eval/src/window_approval.rs:104-140`). The `applied` map is filled only in a unit test (`:210`).
4. Minimal design (section 5): trust the contract **as it is on the protected base branch**. An entry present there passed the human gate of the repository. An entry only in the PR head is shown, not applied. This needs repository settings and one comparison in Core; it adds no identity system.

## 2. What the repository enforces today (evidence)

| Item | Value | Source |
|---|---|---|
| Ruleset `main` (id 23920447) | active; target `refs/heads/main`; rules: `deletion`, `non_fast_forward`, `pull_request` | `gh api repos/rapiddweller/archkeel/rulesets/23920447` |
| Pull request rule | `required_approving_review_count: 0`, `require_code_owner_review: false`, `dismiss_stale_reviews_on_push: false`, `require_last_push_approval: false`, `required_reviewers: []`; merge methods `squash`, `rebase` | same |
| Bypass actors | none listed (`[]`) | same |
| Classic protection of `main` | required status check `PR gate`; `required_signatures: false`; `enforce_admins: false`; no `required_pull_request_reviews` key | `gh api …/branches/main/protection` |
| `release/5.0` (the base of this review PR) | **not protected** (HTTP 404, `protected: false`); no ruleset covers it | `gh api …/branches/release/5.0/protection` |
| `CODEOWNERS` | **absent** (`git ls-files | grep -i codeowners` is empty) | repository |
| `PR gate` workflow trigger | PRs to `main` and `ci/**` | `.github/workflows/pr-gate.yml` |
| Stated intent | "The owner restores branch protection and `enforce_admins` after AD-2240 merges. Codex review stays active." | `CONTRIBUTING.md` line 44 |
| Review rule | "One review per PR … The author fixes the findings and the lead checks the fixes." The reviewer can be an agent. | `CONTRIBUTING.md` merge rule 1 |
| Commit attribution | "Commit messages carry no AI or tool attribution lines." | `AGENTS.md` |
| Trusted-base comparison | none: "no run is compared with an earlier run" | `CONTRIBUTING.md` line 126, AD-1260 |

FACT, consequence: a commit does not tell whether an agent or a person wrote it (no attribution lines, same account). A merge to `main` needs a PR and a green `PR gate`. It does not need a human approval.

## 3. What a protected Git review proves, and what it does not

| It proves (if the settings below are on) | It does not prove |
|---|---|
| A GitHub **account** with write access approved **that exact head commit** (the review stores `commit_id`) | That the account is a person and not an agent that holds the person's token |
| The approver is not the last pusher (`require_last_push_approval`) | That the approver understood the architectural meaning of the change |
| A stale approval is dismissed when new commits arrive (`dismiss_stale_reviews_on_push`) | That the content digest in a squash merge equals the reviewed digest: only a Core comparison proves that |
| Files under `CODEOWNERS` paths need an owner's review (`require_code_owner_review`) | Anything about a foreign local checkout or a force push by an admin (`enforce_admins` off) |
| The history is linear and not rewritten (`non_fast_forward` is already on for `main`) | Independence in time: nobody records that the approval came before the push of the agent |
| (Optional) signed commits prove a key, not a human | – |

HYPOTHESIS: "Independently provable human decision" can only mean "an account that the owner controls and that an agent session does not hold". The repository cannot prove that. The owner must keep the review account away from agent sessions. This is an operating rule, not a Git feature.

## 4. Revision binding

| Candidate | Fit | Reason |
|---|---|---|
| **Core `revision.digest`** (existing) | **Use as the document revision of the node files** (not as the authorization identity: section 4b) | FACT: `contract_v2` returns `revision.digest` and `revision.files` (per file SHA-256) (`contract_operation.rs:97-104`). Example (this review): digest `8bd5e71d…770db` for the 4-node tree `examples/today-accepted`. Also returns `git_head` and `dirty`. Survives a squash merge, because it hashes content, not history. Same idea as AD-1810 ("a decision remains valid after a squash merge if the approved content … still match"). |
| Git tree hash of the contract tree | Reject | The `.archkeel.json` files lie in many folders. No single tree object holds exactly them. A hash of the whole root tree changes with every source file. |
| Git blob ids per file | Possible, redundant | Equivalent to the per-file digests; SHA-1 object ids add nothing. |
| `decided_by` / `approved_by` strings | Reject | Free text. AD-2665: "not identity proof". |

Studio already carries a `contract_revision` table (`src/archkeel/explorer_records.py:18-40`) and AD-3207 requires the write to send the expected revision. So the binding exists for **writes**. It does not exist for **approval**.

## 4b. Two identities (owner qualification 8 and correction 7)

Today one digest does two jobs. They are separated.

| | Authorization identity | Document revision |
|---|---|---|
| Question | which architecture did a person authorize? | is the file that I hold the current file? |
| Covers | the **canonical content** of every `.archkeel.json` of the tree **plus the relative path of each file**, so also **which directory holds which node** (the directory ownership) | **every byte** of every file of the tree: the `.archkeel.json` files and the `.archkeel.layout.json` files |
| Outside | layout files, presentation, formatting. **Layout is outside this identity but INSIDE the document revision** | nothing: layout files are inside |
| **Bound by** | **the Git review**: authorization = this content, at these paths, is on the protected base (rule 2 of section 5) | **the writer**: it sends the expected document revision and refuses to save over a stale one (AD-3207; `explorer_records.py:18-40`) |
| Exists today | **no** | partly: Core's `revision.digest` hashes the raw bytes of the node files and excludes layout files |

What changes the authorization identity: any content change; a **renamed folder**; a **moved node**; two nodes that swap directories (the owners change although the content does not). What does not: a **box position** (layout file), a reformat, a new layout file.
Why the path is inside: the directory is the boundary and the owner of the code under it. A node that moves owns other code. That is an architecture change and needs a new authorization. The component `id` can stay the same; the identity still changes.

Measured with the reference definition (`evidence/scripts/layout_digest.py`, `evidence/layout-digest.json`; sha256 over the sorted pairs `(relative directory, canonical node)`; 10 checks, all true): layout file added, box moved, reformat → authorization identity unchanged, document revision changed for the layout cases; one responsibility added, folder renamed (`native/eval` → `native/evaluation`), node moved into a sub-folder, two nodes swapped → authorization identity changed. Today's Core digest (7 node files) stays equal when a box moves and **changes with a reformat**: it is a document revision of the node files, not an authorization identity. The canonical form is proposed, not built (production-authorization list).

## 5. Minimal design on the existing Git review

Two approvals, kept apart (the owner asked for this):

| Approval | Scope | Carrier | Binding |
|---|---|---|---|
| **A. Architecture Contract** (components, grants, interfaces, rules) | The set of `.archkeel.json` files | The PR that changes them, merged to the protected branch | Core `revision.digest` of the tree at the merge commit |
| **B. A runtime Window** (one observed site) | One entry, its site witness and a premise | An entry in the contract (same carrier as A), plus the existing entry digest (AD-1810) | Entry digest **and** the revision digest in which the entry appears |

Rules (HYPOTHESIS, to build):

1. **The agent edits, never approves.** The typed writer (section 6) writes to a working tree on a branch. It writes no approval. The grammar keeps `decided_by` as the word `architect` or `agent` (a record, as today); a role word is not proof (AD-2665), and `declarations` keeps the typed window approvals of today. An approval counts only through rule 2 (presence on the protected base). The grammar refuses any other value of `decided_by` (CONTRACT-MINIMAL.md, violation ST05).
2. **Authorization = presence on the protected base branch.** Core receives the contract bytes of the **base commit** (`git show <base>:<path>` for each node) next to the head. A grant, rule or window entry that also exists in the base revision counts as authorized. One that exists only in the head is "proposed": shown, not applied. A widened entry (changed digest) is proposed again. AD-1810 names this comparison ("M3.3 will show new and widened approvals against the trusted base") but nobody built it.
3. **The human gate is the protected Git review.** The conditions that must hold are in section 5a. This review sets none of them.
4. **A window approval is rejected unless** (a) the entry exists in the base revision, (b) the entry digest matches its content, (c) the observed witness equals the reviewed witness. Today only (b) and (c) exist as codes (`DigestChanged`, `WitnessChanged`); the new code replaces `HumanAuthorizationMissing` when (a) holds.
5. **Contract approval (A) never approves a window (B).** A window entry has its own digest and its own premise. A change of a grant does not apply any window.
6. **No new identity framework.** The only identity is the GitHub account that the repository settings already know.

## 5a. Required trust conditions C1 to C7 (nothing is set here)

State = measured on 2026-12-06 with `gh api` (read only) and from the repository files.

| # | Condition | State today |
|---|---|---|
| C1 | The review credential belongs to a person. No agent session holds it or can use it. | NOT VERIFIED. An operating rule of the owner; the repository cannot prove it. |
| C2 | A change to any `.archkeel.json` (and to the schema and the Gate) needs an approving review from a code owner. | **No.** `required_approving_review_count: 0`; `require_code_owner_review: false`; no `CODEOWNERS` file. |
| C3 | An approval counts only for the exact head commit; a push dismisses it; the approver is not the last pusher. | **No.** `dismiss_stale_reviews_on_push: false`; `require_last_push_approval: false`. |
| C4 | No actor bypasses the rule, including administrators. | **Partly.** The ruleset has no bypass actors; classic protection has `enforce_admins: false`. |
| C5 | The **Gate** that compares base and head and decides runs from the protected base, with credentials that no agent can read. A PR cannot change the Gate that judges it. | **No.** Hypothesis: `pr-gate.yml` runs on `pull_request`, so a PR can change its own workflow; `AGENTS.md` and AD-1251 ask the owner to approve a new workflow file in the PR text only. NOT VERIFIED by experiment. |
| C6 | The decision binds to the exact contract revision: the Gate recomputes `revision.digest` of the head, and compares the entries with the base. | Digest exists (Core). Comparison: **not built**. |
| C7 | The protection also covers every branch that carries a contract (`release/*`). | **No.** `release/5.0` is not protected. |

Not required: signed commits (`required_signatures: false`). They prove a key, not a person.

If **C1 to C7** hold, then "an entry exists in the contract at the protected base" is evidence of a human decision on that revision. If one fails, the evidence is missing and Eval keeps `HumanAuthorizationMissing`, which is UNKNOWN, never PASS. **State today: C2, C3, C5, C6 and C7 do not hold; C4 holds in part; C1 is not verifiable by the repository.** Status: all seven are *blocked* on the owner; none is implemented here.

What this design **proves**: the entry reached the protected branch through the configured review gate, in a commit whose contract digest Core can recompute.
What it **does not prove**: that a person (not an agent with the person's token) clicked approve; the quality of the review; anything for a branch without protection. The last is today's state of `release/5.0`.

## 6. Writer safety checklist (Studio and MCP use one Rust writer)

AD-3207: Studio sends a typed request with the **expected revision**; the same operations serve MCP. AD-3403 states the rules: "A writer must check the revision while its cooperating writers hold the same lock. It must check again immediately before atomic replacement." Neither reader is a write protection boundary.

| # | Check | Evidence or status |
|---|---|---|
| 1 | Both Studio and MCP call the **same typed Rust operation**. No generic dispatcher; no second writer in Python or TypeScript. | AD-3207; NOT BUILT (`serialize_node` exists, no writer: AD-3403, AD-3404) |
| 2 | The request carries the expected `revision.digest`. The writer recomputes it **inside** the write and refuses on a mismatch ("stale revision"). | binding exists (§4); the check is NOT BUILT |
| 3 | Take one advisory lock among cooperating writers (Studio, MCP). Check the revision after the lock. Check it again just before the rename. | AD-3403 requires it; NOT BUILT. NOT VERIFIED which lock primitive works on Windows |
| 4 | **Path traversal**: accept only `<relative dir>/.archkeel.json`; reject absolute paths, `..`, backslash tricks, empty segments, and any other file name. | Reader precedent: `scan.roots` with `..` or absolute path is refused (T6, T7 in `evidence/battery6.out`) |
| 5 | **Symlinks**: open each directory below a held handle with `O_NOFOLLOW`; refuse a symlinked node file and a symlinked component folder; write a temporary file in the same directory; `rename` over the target. | Reader precedent (Unix): AD-3403 `NOFOLLOW`; Core refuses a symlinked node: `unsafe_path` "Escape" (T3, T4). A symlinked folder is **not seen** (T5). On Windows the reader is path-based and weaker (AD-3403). |
| 6 | Write only what the typed model can serialize without changing the document (presence of `null`, `[]`, absent). Refuse the rest. | AD-3403, AD-3404: `serialize_node` writes only some rules and no non-null `declarations` |
| 7 | Bound the size and number of files with the same limits as the reader (1,024 files, 64 MiB). | `core/src/provenance.rs`, `contract.rs:17-21` |
| 8 | Validate the result with the same Core checks before replacing (structural and semantic). A draft may carry warnings; an admitted contract may not. | CONTRACT-MINIMAL.md S5 |
| 9 | Write no approval, no `decided_by`, no timestamp. | grammar (violations S05, S21) |

**Claims this design does not make** (no evidence):
- Atomicity against a **foreign process** (an editor, `git checkout`, a script). The lock covers cooperating writers only. Between the second revision check and the `rename` a foreign write can still land (time-of-check to time-of-use). After the write the writer re-reads the revision and reports a mismatch; it cannot prevent the overwrite.
- Crash safety. `rename` on the same file system is atomic on POSIX. `fsync` of file and directory is needed for durability. NOT VERIFIED on every target file system. NOT VERIFIED on Windows.
- Protection if the checkout is on a network share.

## 7. Older decisions and rules that conflict and must be superseded

FACT: all quotes are from the integration commit `a2deb2e0b`; AD files exist on `release/5.0` unchanged (checked with `git cat-file -e`).

| Source | What it says | Conflict with D | Action |
|---|---|---|---|
| **AD-1810** body | "An architect or an agent, including the lead, can approve. The author and approver can have the same role. Normal PR review and merge govern what enters the contract." Header says it is superseded in part by AD-2260, D10 and D15, but the body is unchanged. | Agent self-approval; "normal PR review" is 0 required reviews today | Supersede the permission section; keep the content-digest section |
| **AD-2405** lines 18-19 | "The owner accepts `decided_by: agent` and `decided_by: architect`. The `approved_by` field is free text." | A role string and free text as approval | Supersede: CONDITIONAL PASS needs the base-revision rule (section 5) |
| **AD-2665** "Limit and check" | "Approval of a declared premise needs a separate human decision and a typed authority record. This change does not invent that record." | Consistent in intent. The record is now defined: presence in the protected base revision | Update the limit; keep the rest |
| **AD-1260**, `CONTRIBUTING.md:126,189-190` | The gate "compares nothing"; "no label approves anything"; "no comparison with a trusted base" | Section 5 needs one comparison with the base revision | Amend for contract and window entries only |
| **`CONTRIBUTING.md` merge rules 1 and 3** | "One review per PR … the lead checks the fixes"; "Codex review stays active"; protection to be restored after AD-2240 | A reviewer can be an agent; no human review is required; measured `required_approving_review_count: 0`, `enforce_admins: false` | Add: a PR that changes a `.archkeel.json` needs a human code-owner review |
| **`AGENTS.md`** "Doors and windows" | "an approval in the contract that a person other than its author decides" | Consistent in text; there is no mechanism | Point to section 5 |
| **`AGENTS.md`** "Interfaces and ports" | "Every new permission is a visible contract decision with `decided_by`." | `decided_by` is no proof | Replace by "reviewed on the protected branch" |
| **`AGENTS.md`** attribution rule | Commit messages carry no AI or tool attribution | History cannot separate agent from human authorship | Keep, but do not use history as proof; the review account is the proof |
| **Flat contracts** | `decided_by: architect` on 75 of 75 native components, 31 of 31 rules, 84 of 353 `requires` entries | Data written as text | Drop with the grammar change (FIELD-COMPARISON.md) |
| **AD-290** | Studio "writes no file"; HTTP API read-only; a `proposals` writer is "planned" | AD-3207 adds typed write operations | Already superseded in part by AD-3207; note it |
| AD-3207, AD-3403, AD-3404 | expected revision; lock then re-check; no authorization | **Consistent with D** | Keep |

## 8. Not verified

- NOT VERIFIED: a Core change that compares base and head contracts. Nothing like it exists; section 5 is a design.
- NOT VERIFIED: the settings in section 5 rule 3 are possible on this plan and organization (I read, not changed, the settings).
- NOT VERIFIED: that squash merge keeps the contract digest equal. HYPOTHESIS: yes, because the digest hashes file bytes; a test is needed.
- NOT VERIFIED: Windows behavior of the lock, `NOFOLLOW` and atomic rename.
