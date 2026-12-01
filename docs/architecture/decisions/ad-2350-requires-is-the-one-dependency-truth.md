# AD-2350: Requires is the one dependency truth

Status: accepted. Decided 2026-12-01.

## Decision

Remove forbidden dependency rules that repeat a missing component requirement.
The complete requires rule decides these crossings.
Complete assignment requires an owner for each module.
Keep the five neutral-profile rules: they forbid a symbol across component boundaries,
including boundaries that a requirement permits.
Record the remaining responsibility intent on the source components.

AD-2260 makes the contract and the language resolver the one truth.
Keeping both rules repeats the same decision.
Keeping the duplicate rules as a fallback would hide a defect in the door instrument.
Fix a missing door in the instrument instead.

## Verification and limit

`tests/test_native_self_core_rows.py` plants a survey import in the module component.
The complete requires rule must fail it.
The five profile rules stay because a component requirement does not forbid a symbol.
The compiler-door rebuild must resolve any difference from the older import graph.
