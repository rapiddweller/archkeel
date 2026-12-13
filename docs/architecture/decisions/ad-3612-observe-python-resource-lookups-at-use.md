# AD-3612: Observe Python resource lookups at use

**Status.** Implementation of #2584 under AD-2260. This narrows the import hold of AD-574 for the listed bindings.

A written import does not perform the lookup. Keep its dependency record.
Use the existing target, binding and module use records to check a single, direct standard library binding.
Apply this to `importlib.resources.files`, `importlib.resources.abc.Traversable` and `importlib.metadata.version`.
Keep the site when sources are incomplete, a binding is ambiguous, or another module can take the name.
A bare annotation of the bound `Traversable` type needs no second window.
Keep executable annotations, calls and escaping reads open.

Classify these lookups, pickle exception references and reflective attribute writes as Python runtime effects.
Keep their scope of uncertainty. Loading a module by name still has a dynamic import window.
An effect change also changes the operation witness.

Do not track a common name such as `files` globally. It would flag unrelated object members.
The native collector tests in `hazards_importers_tests.rs` check the dependency records, alias, missing binding,
unrelated member, re-export, annotation, resource lookup, metadata, write and loader controls.

A written import outside the scan roots can expose a binding. Check the same repository
snapshot for named, renamed, star and module imports before removing a window. An
unrelated member keeps the local proof intact. The proof indexes written bindings once.

Reading inspect.getattr_static or importlib.metadata.PackageNotFoundError can leave
a Python runtime window. Neither operation identifies a dynamic module load.
A class pattern can expose the same namespace as a direct attribute read. Keep its window at the keyword.
