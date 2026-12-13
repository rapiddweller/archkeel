# AD-3930: Scope foreign type bindings to their readers

Issue #2534. A contract type bound to `pandas:DataFrame` held an import ban
at UNKNOWN without a change to the source. Eval had lost the difference
between a type and a module claim.

Eval keeps separate holds for active type bindings from public declarations
and grants. It counts declarations per component and selector. An operation
or constant at the same selector still has its own hold. Planned selectors
also supply module names to `subjects::planned`. They and explicit module
claims keep their existing scope checks. Standard library
types keep their existing treatment.

The run keeps both sets of holds. `needed::reads_type_bindings` makes each
rule kind state its need. Dropping all binding holds is unsafe:

- `complete_requires` checks type transport and member grants.
- `signature_conformity` compares declarations and their bound types.
- `interface_boundary` checks the provider's public selectors.
- `unused_public` selects public items from that same surface.

The other rules decide from independent evidence:

| Kind | Evidence |
| --- | --- |
| `root_layout` | Immediate children of the root |
| `complete_assignment` | Module inventory and component ownership |
| `file_size` | Selected files and line counts |
| `forbidden_dependency` | Observed imports, symbol routes and chains, not contract types |
| `sibling_isolation` | Imports between the selected siblings |
| `no_component_cycles` | Import paths and their owners |
| `layer_order` | Component labels in requirements and their layers, not granted names |
| `external_dependency_scope` | External imports and permitted sources |
| `complete_external_scope` | External imports and the scope rules that cover them |
| `forbidden_construct` | Observed code and source selectors |

The built-in checks read runtime loads and window coverage. Neither needs
a contract type. Missing source coverage still holds the affected checks.
The rule kind is the unit of this decision. Eval does not infer that a
specific declaration is irrelevant to a rule that reads types.

See `tests/test_cli_native_python_binding_scope.py` and
`src/native/eval/src/namespace_tests.rs` for the probes.
