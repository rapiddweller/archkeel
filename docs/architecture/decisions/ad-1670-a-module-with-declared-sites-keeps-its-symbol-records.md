# AD-1670 A module with declared sites keeps its symbol records

**Status.** Accepted. Issue #2088, part of #1919. It amends [AD-518](ad-518-the-python-collector-writes-the-symbol-declarations-that-it-binds-once.md) item 4 (the module gate).

**Reason.** The collector wrote no symbol record for a module with a site of a trojan horse (`getattr`, `pickle`, `importlib.metadata`, `__dict__`). A contract could declare each site, and the rules then read the scope as known. The names of the module stayed without a record, so `boundary_types` named `no_record` for each name that such a module defines. On the CE frame (CE `42d31f47`, `CE-ZERO.patch`, the declarations and 13 placeholders; 255 PASS, 21 UNKNOWN), `resources.api` and `authoring.application.app` were two of the six `*-API-TYPES` rules that waited for this.

**Decision.**
1. A module keeps its symbol records when each site of the module is a dynamic site that cannot write the names of the product. The module gate keeps two blocks:
   - a change of the import system;
   - an `eval` or `exec` whose mapping is `shared` or `unknown`, or that the scan did not classify. A `fresh` mapping and a call without a mapping (the code runs in the names of the caller) do not block.
2. The model decides the verdict, as before. Each undeclared site is a gap with the effect `every_module`, so each rule that reads code stays UNKNOWN with `scope_incomplete`. A declared site with an empty `changes` leaves no effect, and the rule reads "PASS under N declared reaches". A declared `changes` keeps the effect for the named modules.
3. An import whose source module is a hazard module is a route again, because the source binding is no longer withheld (`source_binding_unique`).

**Rejected.**
- A list of the declared sites in the scan request. The model already matches each declaration to its site and narrows its effect. A second matcher in the collector would be a second source of the same fact.
- A flag on each record and a filter in the model. Every reader of the symbols section would need the filter.
- A rule on the name of the site (`setattr` is safe, `eval` is not). The contract declares what a site does. The collector blocks only the sites that it can prove write the names.

**Limit.**
- A site that is declared with an empty `changes` is trusted as the contract says. `eval(text)` with no mapping runs in the names of the caller; the lead accepted this form with the `fresh` form.
- Other readers of the symbols (interface rules, UML target) see the records of a hazard module too. The same effect holds them while a site is undeclared. On the CE frame, 26 more `interface.usage_unknown` entries name `escaped_name` at one site (`external_effects.py:88`). They were not decided before. No verdict changed.
- The positions of types that name a standard type, and the members of a class with a generic or imported base, stay named gaps (#2239, and the class rules of #2088).

**Tests.** `tests/test_cli_python_hazard_symbols.py` (a declared module passes under its reach; an undeclared site, a declared change, a `shared` mapping and a two-shape definition each keep UNKNOWN) and `native/python/src/survey/hazards_namespace_tests.rs` (which modules keep records).
