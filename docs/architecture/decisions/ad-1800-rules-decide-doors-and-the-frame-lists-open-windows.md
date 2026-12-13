# AD-1800: Rules decide doors and the frame lists open windows

Superseded in part by AD-2260 (window semantics).

Status: accepted (owner decision D1, 2026-11-29). This implements [AD-1720](ad-1720-the-self-contract-states-the-evidence-first-target.md).

## Decision

A door is written structure. A window is a runtime effect that the scan cannot bound. A proved violation gives FAIL even if the rule also has an open window.

For each linked scan, the model lists the windows that meet each rule's read set. A window no longer holds the door verdict. The rule still needs its scope proof for missing inputs. `FIXED-RUNTIME-LOAD` still fails on a proved fixed target.

The core adds one `WINDOWS-ACCEPTED` rule per frame. It qualifies the ID with the part ID in a system. An open window gives this rule UNKNOWN. A complete window inventory with no window gives it PASS. A missing input that prevents a complete inventory keeps this rule UNKNOWN too.

The JSON frame keeps the verdict row format and adds `rule_windows` links and `windows` findings. Each finding gives its site, cause and first action. Text and Explorer report the door verdict and window count. The existing frame scope checks stay in place.

## Classification

The model uses the gap kind and typed observations. It never reads reason text to decide the class.

| Gap | Class |
|---|---|
| Dynamic import limit, observed loader or other runtime hazard with a valid effect and site | Window |
| Observed runtime effect, such as a reflective write, an import-system change or an outside-file writer | Window |
| Dart mirror or isolate use with a valid effect and site | Window |
| Internal dispatch marked as runtime effects only, with both endpoints observed | Window |
| Collection gap without the runtime-only dispatch evidence above | Missing input |
| Source resolution gap without specific runtime evidence, including unresolved written imports, names or types | Missing input |
| Private attribute access limit without a typed runtime effect and site | Missing input |
| Other exception, invalid effect, unobserved endpoint, missing compiler facts for written structure, exhausted budget or contract scope gap | Missing input |

The effect limits which rules read a gap. An effect alone does not classify a gap as a window.
If a generated Rust body prevents the compiler from ruling out a runtime-only pair, the runtime window keeps that cause.

## Limits

An ambiguous gap keeps its previous hold. Rules can still be UNKNOWN if a window also caused the scan to miss a required input. A saved reply is not a new linked scan.

Existing declarations close no window in `WINDOWS-ACCEPTED`. Independent approval is a separate change. The release identity check requires the new row, as it requires the fixed-load row.

Rejected: one switch per rule. It requires each contract author to choose the same distinction. Rejected: keeping a window as the primary reason on each affected rule. It hides the door verdict.

The CLI probes check a proved violation with an open window, a clean door with an open window, missing source, a clean frame and two system parts.
