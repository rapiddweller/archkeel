# AD-4107: Govern structural boundaries

**Status.** Product direction for 5.0. Supersedes the product framing in
[AD-2260](ad-2260-doors-and-windows-the-one-model.md). Existing contract commitments remain in force
until an authorized revision changes them.

**Measure deeply. Govern structurally.** The [shipbuilding map](../boundaries-interfaces-evidence.md)
connects the design to its owners and source. A private implementation change that preserves all
commitments needs no architecture edit.

1. Specify ownership, responsibilities, interfaces, allowed dependencies and structural rules.
   The provider publishes capabilities. A consumer selects whole capabilities or a narrower set.
   Only specify a signature or data guarantee when changing it requires an architecture decision.
2. Keep observed calls, fields, bindings, locations and coverage in evidence. Never copy a trace
   into the contract as a permission list. Transport alone grants no member access.
3. Use one model for enforcement, architecture intelligence and engineering observations.
   Eval alone decides binding rules. A metric or observation has no verdict of its own.
   A responsibility statement guides review. It does not prove that the implementation complies.
4. Check first-party production code. Preserve direct external bindings and workspace re-entry.
   Test visibility in Discovery does not select verification inputs.
5. Keep each binding violation and its evidence. A missing fact that can change a decision gives
   UNKNOWN unless a violation already proves FAIL. An approved premise can give CONDITIONAL PASS.
   An empty detector result cannot prove complete coverage.

**New roots.** The shared Writer sets `contract_mode: structural` on `init_contract`.
It does not set the mode on children. Omission on an existing root keeps the previous policy.
Changing the parser default instead would silently change existing commitments.

**Cost boundary.** Before adding language analysis, demonstrate which architectural decision changes.
Keep the observation when no decision depends on further resolution. Do not fix the measured application
to accommodate the analyzer.

**Rejected.** Treating every language construct as a violation obscures architectural decisions.
Automatically granting all observed dependencies would make the implementation its own specification.
Neither approach protects encapsulation.

## Amendment: what a PASS states

Status: approved by the owner on 25 December 2026. It applies to all contract modes.

> A PASS of a structural rule states: in the scanned source files, no written import, call or type use
> breaks the rule. It does not state what a browser, a library or the program loads or changes at run
> time. It does not cover an implicit call that has no written name.

- A wrong PASS is a defect, and P0, only when a written form in a scanned file breaks the rule and
  ArchKeel reports neither a finding nor a gap.
- Each other counter-example is a known limit. Document it once in [known limits](../../known-limits.md).
  Do not build a check for it.
- Loader forms that the collectors already recognize keep their verdicts.
- A written Python call that can reach the forbidden module without a written import gives UNKNOWN,
  never FAIL ([AD-4522](ad-4522-hold-python-module-dependencies-for-open-call-names.md)).
- **Rust.** `external_dependency_scope`, `complete_external_scope` and a direct `forbidden_dependency`
  between modules decide from the written code. They need no compiler build. A path in macro tokens, in a
  `macro_rules!` body, in an attribute or in a derive list is written. A `use` or a `mod` behind a `cfg` is
  written too. A call without a written path to its target gives UNKNOWN if the forbidden module declares
  its name. The expansion of an external macro, attribute or derive holds no rule. ArchKeel proves no
  identity of a macro or a derive.
- **Rust macros of the workspace.** A path in a macro body belongs to the module that defines the macro, and
  a rule on that module decides. A module that calls the macro depends on the module of the macro, as with a
  function call. The arguments that a call writes belong to the module of the call. A path that the body does
  not finish, as `crate::$name`, leaves the module of the macro open. Limit: `cli` calls `go!()`, and the body
  of `go` in `util` writes `crate::http::send()`. A rule that forbids `util -> http` gives FAIL. A rule that
  forbids `cli -> http` can give PASS. It can also give PASS if `cli` gives only a part of the path, as
  `go!(http)` for the body `crate::$name::send()`, or if it uses a module that a macro re-exports
  (`pub use crate::$name;`). The owner accepted this limit on 27 December 2026. The code that a procedural macro of the workspace writes is generated
  code and holds no rule.
- `WINDOWS-ACCEPTED` covers the runtime forms that a collector recognizes. It does not state that no
  other form exists.

This limits rules 1 and 3 of [AD-2260](ad-2260-doors-and-windows-the-one-model.md).
