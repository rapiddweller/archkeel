# AD-2612: Read Python import bindings once

The Python survey reads the binders and written imports of each source once. The outside pass uses
the scanned package facts and import records to follow re-exports. Each outside file keeps its own
evidence. The survey then marks imports whose parent namespace can change. It adds attribute reads
without reading the import statements again.

A text filter can miss a module name. For example, Python normalizes `ａｐｐ` to `app` in an import.
The outside pass reads the parsed import instead. It uses the same lookup as the scanned sources.
The scan roots remain the boundary of the published import records.

The alternative reruns the scanned import and escape walks to find the source of each outside
effect. That repeats the work and can hide an outside effect when an inside file has the same effect.

`outside_tests.rs` checks the normalized import. `imports_tests.rs` and the Python collector suite
check written import records, attribute uses, and the affected namespaces.
