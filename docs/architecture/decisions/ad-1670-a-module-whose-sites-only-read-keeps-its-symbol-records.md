# AD-1670 A module whose sites only read keeps its symbol records

**Status.** Accepted. Issue #2088, part of #1919. It amends [AD-518](ad-518-the-python-collector-writes-the-symbol-declarations-that-it-binds-once.md) item 4 (the module gate).

**Reason.** The collector wrote no symbol record for a module with a site of a trojan horse. A contract can declare each site, and the rules then read the scope as known. The names of the module stayed without a record, so `boundary_types` named `no_record` for each name that such a module defines. On the CE frame (CE `42d31f47`, `CE-ZERO.patch`, the declarations and 13 placeholders; 255 PASS, 21 UNKNOWN), `resources.api` and `authoring.application.app` waited for this.

**Decision.**
1. A module keeps its symbol records when each of its sites reads or serializes and cannot write a name of the module. The sites are `importlib.metadata`, `importlib.resources`, `inspect.signature`, `types.CodeType`, `module_value`, `pickle.dumps` and `pickle.dump`. Every other site keeps the module withheld, as before: `globals`, `locals`, `eval`, `exec`, `__builtins__`, `pickle.loads`, a change of the import system.
2. The model decides the verdict, as before. Each undeclared site is a gap with the effect `every_module`, so each rule that reads code stays UNKNOWN with `scope_incomplete`. A declared site with an empty `changes` leaves no effect, and the rule reads "PASS under N declared reaches". A declared `changes` keeps the effect for the named modules.
3. An import whose source module keeps its records is a route again (`source_binding_unique`).

**Rejected.**
- Keep the records of every dynamic site and let the model hold. A first version did this. The plant `globals()['f'] = lambda: 1` then gave a FAIL that Python 3.12 refutes (`tests/test_cli_python_symbols.py`, `globals-write`). A hold stops a PASS. It does not stop a FAIL that a wrong record proves.
- A list of the declared sites in the scan request. The model matches each declaration, and the collector would match it a second time.
- Keep the records of an `eval` with a fresh mapping. The code that it runs can still import and write.

**Limit.**
- `importlib.resources.files` imports the package that it names, and code of that package can write a name. The contract states the loaded package in `loads`. An undeclared site keeps the rule UNKNOWN.
- Modules with a `setattr`, `__dict__` or `getattr` site (`errors.base`, `exporters.lifecycle`, `base_entity` in CE) stay withheld. They need the declaration in the collector, or a filter in the model.
- Other readers of the symbols (interface rules, UML target) see these records too. On the CE frame the interface gaps went from 128 to 131 and no verdict changed.
- No rule of CE flips by this record. The positions now name the next cause: a standard type (#2239), a facade escape (#2240) or a class that a tuple stores.

**Tests.** `tests/test_cli_python_hazard_symbols.py` (a declared module passes under its reach; an undeclared site, a declared change, an `eval`, a `globals()` write, a two-shape definition and a replacing decorator each keep UNKNOWN) and `native/python/src/survey/hazards_namespace_tests.rs` (which modules keep records).
