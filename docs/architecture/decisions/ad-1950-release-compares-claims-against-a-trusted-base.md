# AD-1950: Release compares claims against a trusted base

Status: superseded by [AD-2260](ad-2260-doors-and-windows-the-one-model.md): release condition A, the trusted-base comparison and the two-frame approval gate are deleted. Earlier status: proposed. This decision covers the release part of #2172.

## Decision

Use the same candidate wheel to scan the candidate commit and a trusted ancestor.
Scan both revisions in fresh, detached worktrees of the same Git repository.
Ignored build files in the release checkout can change results. Do not reuse its frame.
Check each frame against its checkout, its contract bytes and the core in the wheel.
The comparison includes inside contracts and checks their rule IDs against the core's record.
Reject another repository, a non-ancestor base, or a change of contract path or scan identity.

Keep the comparison as JSON with the release frame. Include:

- Added, removed and changed claims. Keep both contents, the approval roles and the rule links.
  Mark a list that grows without losing an entry.
- Added, removed and changed window IDs across the full inventory. Use the core's diagnosis when it is present.
- Changed rule rows and rules that read the changed evidence.

Report a move only when both frames name the same caller module, compiler cause, configuration
and target module. Require matching Git source at both sites and a unique match.
A source file can keep its path or have an exact Git rename. A matching line must be unique in
each file. When a site has no line, require the same file bytes.
When the evidence is absent, report an added ID and a removed ID.
Request topology in the paired scans. The core includes system explanations only with topology or HTML.

The final 5.0 job reads `ARCHKEEL_5_TRUSTED_BASE` from the repository settings.
The release owner sets it to the full commit ID. The job refuses a missing base.
An operator can run the same comparison on another checkout, for example DATAMIMIC CE:

```sh
uv run --locked python -m tools.release_system compare "$WHEEL" "$BASE" \
  --root "$CHECKOUT" --config archkeel.toml --output comparison.json
```

## Rejected

A base report from another job does not prove which core or checkout produced it.
Equal counts do not prove that the same windows remain.

## Limits

This comparison records evidence. The release policy in M5.2 decides what the release accepts.
The existing AD-991 verdict check still applies. The compiler explanations and legacy reach
links in a frame can be incomplete. The comparison does not infer a move from reason text.
The comparison refuses system-level rules. The current release system declares no such rule.

`tests/test_cli_release_compare.py` checks the comparison and the refused inputs.
