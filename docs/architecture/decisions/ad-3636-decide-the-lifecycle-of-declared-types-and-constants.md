# AD-3636 Decide the lifecycle of declared types and constants

The marker-6 projection held every `lifecycle` field under `S6 lifecycle`.
A contract with one planned `Row` kept the run at UNKNOWN with `contract_hygiene_not_ported` (#2617).

Eval now decides the lifecycle of declared types and constants in `eval/src/lifecycle_conformity.rs`.
The check reads only declared bindings and declared type names. It infers no binding and no type.

| Case | Result |
| --- | --- |
| A planned declaration has no binding | Decided from the contract. The hold retires. |
| A planned declaration has a binding and the scan observes the item | Finding `lifecycle.planned_built`. The hold retires. |
| A planned declaration has a binding and the scan proves absence with complete coverage | Decided. The hold retires. |
| A planned declaration has a binding and the evidence is incomplete | Not decided. The hold stays: UNKNOWN, never PASS. |
| A built declaration names a planned type | Finding `lifecycle.planned_referenced`. |

These holds stay visible as `contract_hygiene_not_ported` under `S6 lifecycle`: `Operation.lifecycle`
(also for methods), `Grant.lifecycle`, and a type or constant with incomplete binding evidence.
`complete_requires` already refuses an import that a planned operation or grant covers.
Owner disposition for the operation and grant holds is open. No code retires them silently.

S8 constant type, member conformity and signature conformity are unchanged.
They retire only under an active `signature_conformity` rule, with the per-declaration conditions in `hygiene.rs`.
