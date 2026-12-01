# AD-2200: Publish exact native values and hide internal types

**Status.** Accepted. `decided_by: agent`, `approved_by: lead` for each port.

## Decision

| Caller | Publisher | Exact port | Rationale |
|---|---|---|---|
| `report-ruling` | `model` | `native.archkeel_model:Held` | Publish at the model root. The explanation reads the held pairs and their origins from the model's reason (AD-484). |
| `core-contract` | `contract` | `native.archkeel_contract.policy:TreeError` | Publish the error that `assemble_tree` returns. The core converts it to a request for missing paths or a refusal through the existing `policy` grant (AD-366). |
| `py-reply` | `facts` | `native.archkeel_facts.pyminor:PythonVersion` | Publish the typed request version. The caller uses the existing `facts` grant to copy the validated text into provenance. |
| `model-uml` | `contract` | `native.archkeel_contract:ItemId` | Publish the contract item ID at the crate root. UML compares endpoint IDs and names the entity ID in a mismatch. The same grant covers both reads in `uml_symbols.rs`. |

Use the Boolean `MacroDef::visible_at` view for macro visibility. Use `Sites::path_names` for the
decoded names of a site. Use `Engine::require_model` to check the accepted commit. It returns only
success or the reason the model is missing. The engine owns and drops that model. The scan bounds
and path arena stay with their owners. No scan or reply behavior changes.
