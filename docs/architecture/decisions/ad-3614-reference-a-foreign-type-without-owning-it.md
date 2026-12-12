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
The linked Python scan must observe a direct, absolute import of the exact class
from a standard library target. A local alias of that import is valid. An unresolved
target, a shadowing project module or an incomplete inventory supplies no proof.
A scan does not import Python code to discover classes.

Facts pins the public class exports of fractions, random and statistics for each
supported Python minor in standard_types.txt. The reference inventory comes from
CPython 3.11.12, 3.12.10, 3.13.15 and 3.14.7. test_native_standard_library.py checks
each class against the public exports, defining module and qualified name of the
running interpreter. Only entries shared by all contributing parts of a profile
survive a join. Other external references remain unmeasured.

The identity applies to the scan. An import by a consumer can establish that
a library exports the class. It grants no other consumer access. A conflicting
local namespace in any part keeps the reference open.

This proves a library declaration for the selected version. It does not certify
the runtime environment. Unchecked consumer grants still hold S8 member conformity.
Use complete_requires to evaluate those grants.
Signature checks cannot verify a foreign definition against local source.
Layout checks keep their own scope.

The Core tests in scan_scope_external_type_tests.rs and contract_operation_v6_tests.rs
cover two consumers, a misspelling, an absent module, a local module and independent layout results.
