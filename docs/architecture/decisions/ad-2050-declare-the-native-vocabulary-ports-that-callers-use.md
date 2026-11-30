# AD-2050: Declare the native vocabulary ports that callers use

Status: accepted. `decided_by: agent`, `approved_by: lead` for each grant below.

## Decision

Grant the eight exact type ports below for nine calls. The contract records `decided_by`
on each grant. The `requires` schema has no `approved_by` field, so this decision records
the lead's approval. Publish five of these types where the target component does not yet list them.

| Source | Target | Type port |
|---|---|---|
| `model-run` | `contract` | `window_patterns:WindowPattern` |
| `model-proof` | `model-graph` | `observed:Dynamic` |
| `ts-records` | `ts-walk` | `walk:Syntax` |
| `rs-modules` | `rs-workspace` | `manifest:Manifest` |
| `rs-edges` | `rs-workspace` | `manifest_lines:LineIndex` |
| `rs-edges` | `rs-text` | `macro_items:ItemLevel` |
| `ts-dump` | `ts-sites` | `site_names:Names` |
| `ts-dump` | `ts-input` | `kinds:KindMap` |

## Why

The callers already read these types. The two `Manifest::legacy` calls use the same
port. Grant a type rather than its module so the other names in the module stay outside
the port. Keep the Rust calls in their usual dot form.

## Evidence and limit

In a scratch copy of `2c6e5fdd5`, spelling the nine exact paths gives nine
`NATIVE-REQUIRES-COMPLETE` violations without the grants. The same crossings give no
violations with the grants and the five public names. The full rule still reads UNKNOWN
because other call and publication evidence is missing. This decision changes no proof rule.
