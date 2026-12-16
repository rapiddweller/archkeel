# AD-4038 Share the checked evidence index in Store

Store checks each reply before admission. FACTS defines the records.
The architect permits Store to read these fields for the checks:

- `Evidence`: `id`, `file`, `line`, `end_line`, `column`, `excerpt`.
- `Input`: `path`, `digest`, `role`.
- `FileFact`: `id`, `rel_path`, `module`, `package`, `evidence_id`.
- `SourceFileFact`: `id`, `rel_path`, `evidence_id`.
- `Coverage`: `gaps`.

Both reply shapes use the same checks for input paths and evidence IDs.
Reject duplicate and empty IDs before any lookup. Keep one index for
the reply. Use it for file ownership, record references, call witnesses
and diagnostics. A missing reference still prevents admission.
