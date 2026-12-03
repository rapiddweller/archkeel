# AD-1810: A contract decision closes one runtime window

Superseded in part by AD-2260 (window semantics).

The owner target D10 and D15 supersedes the agent-approval permission below.
An eligible independent human must approve. Equal role strings can name distinct
people; role strings and content digests do not prove identity or authority.
The current path has no established binding to trusted human authority.

Status: accepted (owner decision, 2026-11-30). This revises D2: the contract holds the approval.

## Entry and trust

Contract schema 3.24.0 adds these fields to `declarations.trojan_horse_reach`:

| Field | Meaning |
|---|---|
| `authored_by` | Author role: `architect` or `agent`. |
| `decided_by` | Decision role: `architect` or `agent`. |
| `approved_by` | The person or agent role that approved the decision. |
| `premise_id` | ID of the `user_code_outside_product` premise in the same contract. |
| `path` | The repository-relative path of the observed site. |
| `entry_digest` | SHA-256 of the approved entry and premise content. |

The entry also needs its existing `rationale`, `scope`, `statement`, and form. Use `user_code: true`
and name one Python `eval` or `exec` site. An architect or an agent, including the lead, can approve.
The author and approver can have the same role. Normal PR review and merge govern what enters the contract.
M3.3 will show new and widened approvals against the trusted base.

## Content binding

Compute SHA-256 over the UTF-8 form of `{"entry": <entry>, "premise": <premise>}`. Omit
`entry_digest` from the entry. Sort object keys at every level. Keep array order and use compact
JSON with no trailing newline and non-ASCII characters written as UTF-8. This includes both
rationales and the declared path, scope, statement hash, and form. Changes to other entries,
JSON layout, or Git history do not affect the digest. A decision remains valid after a squash
merge if the approved content and site still match.

The core checks the observed path, scope, statement hash, and form. A line hint cannot resolve
ambiguity. When it can still identify a site whose content changed, the window says `Entry stale`.
When it cannot identify one site, the declaration diagnostic names the ambiguity or missing site.
Missing approval fields, a widened or duplicate entry, and contradicted declarations close
nothing. Existing checks still reject missing rationale, shared namespaces and import-system
writes. An `eval` form also needs call namespace evidence because annotation evaluation shares the form.
Legacy declarations still provide their door receipts but close no window.

## Verdict and scope

An approved finding stays visible with its premise ID and both roles. Passing rows that read
it say `PASS under assumption <premise id> (decided_by: agent|architect)`. A passing UML target
uses the approvals of the root scope it checks. `WINDOWS-ACCEPTED` stays
UNKNOWN when one open window remains or the inventory is incomplete. A proved violation still wins.

All other window kinds stay open. A following change will consider approvals for specific
patterns within each kind. That change is outside AD-1810.
