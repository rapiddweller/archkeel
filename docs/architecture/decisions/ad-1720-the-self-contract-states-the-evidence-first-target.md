# AD-1720 The self-contract states the evidence-first target: doors are decided, windows stay visible

Superseded in part by AD-2260 (window semantics).

**Status.** Accepted (owner decision 2026-11-29). It changes the ownership that [AD-518](ad-518-the-python-collector-writes-the-symbol-declarations-that-it-binds-once.md) rules 3 and 4 gave. It builds on [AD-1710](ad-1710-name-the-import-that-blocks-a-boundary-type-route.md) and AD-1711.

**Reason.** AD-518 lets the Python survey withhold the records of a name or a module when it doubts them. The model then cannot apply a declaration, and one text names several causes. AD-1710 measured the effect on DATAMIMIC CE: 268 of 278 `no_record` rows are an unproved source binding at 111 import sites. Six proof PRs (#2235, #2251, #2255, #2262, #2272, #2273) tried to prove an absence form by form and did not converge. A first positive proof form (#2285) admitted 0 of the 268 rows. Audits found collector-set fields that act as a decision (an empty hazard list, an absent `route_complete` read as complete).

**Decision.**
1. **Doors are decided.** A door is a structural fact: a written import or a published name. A rule over doors gives PASS or FAIL. A fixed target through a runtime loader API is a door and fails `FIXED-RUNTIME-LOAD`. [AD-1920](ad-1920-literal-targets-in-import-syntax-are-doors.md) distinguishes loader APIs from written import syntax.
2. **Windows stay visible.** A window is runtime or dynamic behaviour that the scan cannot bound: `exec`, reflection, a plugin, a dispatch that the scan cannot see. A window is UNKNOWN with its site, cause and first action. Only two actions close a window: an approved declaration (checked site or premise, approved by a person other than its author, shown as PASS under assumption), or a change in the application that makes the window a door.
3. **The collector observes.** Each collector (Python, Rust, TypeScript, Dart) writes each observed candidate with its evidence and names each blocker with its site. It does not withhold evidence to express doubt. It does not admit a fact from a flag or an empty detector.
4. **No proof grammar per form.** ArchKeel does not add a proof form for each new code form to reach zero UNKNOWN. A narrow fix of a misleading default (an absent value read as proven) lands one reader at a time, with a negative twin.
5. **Invariant.** Replace a proven input with an opaque one, and the result must not get stronger.

**What the contract measures.** The responsibility lines (no withholding, no admission from a flag or an empty detector) cannot be seen in imports. Review checks them, as AGENTS.md states. Component boundaries, `requires` and `public` stay measured by `NATIVE-INTERFACE-BOUNDARY` and `NATIVE-REQUIRES-COMPLETE`.

**Measured** with `make self-check` on main plus this record: gate green, 0 violations, no verdict change.

**Not decided here.** The release condition (AD-991) and the approval mechanism for declarations. The central plan tracks both.
