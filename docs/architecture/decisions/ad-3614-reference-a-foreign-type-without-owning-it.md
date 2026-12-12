# AD-3614 Reference a foreign type without owning it

The owner authorized an explicit external reference for #2614 on 2026-12-12.
This amends the Marker 6 grammar in AD-3405.

Declare the type once in the node that describes the operation.

```json
{"kind":"external","name":"PythonRandom","reference":"random:Random"}
```

Use PythonRandom in that operation's signature. Consumers grant the operation.
An external reference creates no public item, module port, member permission or transitive grant.
A local definition still needs its actual owner. Do not ignore a whole standard library namespace.

Eval needs evidence of the exact exposed binding. A module import alone proves no exported class.
Python does not inspect the installed standard library. The reference stays open without that evidence.
Signature checks cannot verify a foreign definition against local source.
Layout checks keep their own scope.

The Core tests in scan_scope_external_type_tests.rs and contract_operation_v6_tests.rs
cover two consumers, a misspelling, an absent module, a local module and independent layout results.
