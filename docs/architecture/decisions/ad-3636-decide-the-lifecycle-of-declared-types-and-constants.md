# AD-3636 Decide the lifecycle of declared types and constants

AD-3931 retires the operation and grant lifecycle holds. This record covers types and constants only.

The marker-6 projection held every `lifecycle` field under `S6 lifecycle`.
A contract with one planned `Row` kept the run at UNKNOWN with `contract_hygiene_not_ported` (#2617).

Eval now decides the lifecycle of declared types and constants in `eval/src/lifecycle_conformity.rs`.
The check reads only declared bindings and declared type names. It infers no binding and no type.

| Case | Result |
| --- | --- |
| A planned type that no other declaration names | SM19 coverage gap. The hold stays, with or without a binding. |
| A planned type that another declaration names, with no binding | Decided from the contract. The hold retires. |
| A planned type or constant has a binding and the scan observes the item | Finding `lifecycle.planned_built`. The hold retires. |
| A named planned type has a binding and the scan proves absence with complete coverage | Decided. The hold retires. |
| A planned type or constant has a binding and the evidence is incomplete | Not decided. The hold stays: UNKNOWN, never PASS. |
| A built declaration names a planned type | One finding `lifecycle.planned_referenced` for each planned type, including error types. |

A type or constant with incomplete binding evidence stays visible as `contract_hygiene_not_ported`
under `S6 lifecycle`. `complete_requires` refuses an import that a planned operation or grant covers.
AD-3931 records the owner decision for operation and grant lifecycle.

S8 constant type, member conformity and signature conformity are unchanged.
They retire only under an active `signature_conformity` rule, with the per-declaration conditions in `hygiene.rs`.
