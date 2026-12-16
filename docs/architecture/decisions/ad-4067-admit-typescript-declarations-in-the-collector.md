# AD-4067 Admit TypeScript declarations in the collector

The owner assigned TypeScript declarations and calls to the TypeScript collector.
Collect selects the mode and supplies the inventory. It no longer supplies a
callback that can skip admission. The collector consumes the typed document
from the same compiler run. Store still checks the common reply invariants.

The old path serialized declarations into JSON and decoded a second model.
The second model permitted absent providers and unknown record kinds. The
embedded compiler supplies a provider and a closed record type. Keep the
64 MiB serialized output check. It measures size without building a JSON tree.

Link a written type only to a unique declaration. A missing or ambiguous
declaration stays unproven. Keep the difference between line citations and
full spans. Do not substitute inferred types for written types.

Check compiler failures, exports, aliases, calls, diagnostics and the shared
query against the same projects. Compare measured evidence separately from
build identity.
