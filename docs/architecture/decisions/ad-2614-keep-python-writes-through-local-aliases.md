# AD-2614: Keep Python writes through local aliases

A direct attribute store through `p = pub` has its own writer window if the survey can follow
the preceding bindings to one module import. Each name must have one written binder.
A binding in a nested body is available only in that body. Class body bindings are not followed.
An ambiguous import or a write to the source namespace leaves the alias unproved.

The assignment still hands on the module. Its escape window says that the use does not locate a
write. The writer window names the separate store and its module when there is evidence.
Removing the escape would assume that all uses of the alias are visible.

`uses_tests.rs` checks module and function aliases. Rebinding, a branch, a class, and writes to
the source or package parent are controls. `test_cli_python_writer_sites.py` executes the store
and checks the writer window at its line.
