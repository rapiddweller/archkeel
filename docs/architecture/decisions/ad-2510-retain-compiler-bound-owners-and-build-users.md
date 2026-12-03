# AD-2510: Retain compiler-bound owners and build users

The Rust door inventory retains the compiler's nominal owner of an operation.
A Cargo direct dependency check cannot establish whether the compiler bound an operation.
A named path still uses the provider it names. The collector does not assign a hidden
trait implementation to the caller. A bound generic call uses its trait door.
External scope rules read the written crate under AD-2550.
An unresolved operation and an unlocated site still hold the rules that read them.

Cargo reports build scripts as workspace targets. The check and release receipts
must account for them. The compiler source root distinguishes their crate names.
For a written re-export use, `unused_public` reads the exact definition that rustc
binds. Dependency rules still read the written provider. An unused alias does not
become used because it shares a definition with a used alias.

The external scope rules allow these roles:

- Rust attribute readers use `proc_macro2` to inspect tokens.
- Python survey routes and targets use `ruff_python_ast` to read the parsed tree.
- Python statement and use readers use `ruff_text_size` to compare source ranges.
- The Dart package reader uses `saphyr` to read YAML package keys.
- The TypeScript page reader uses `tree_sitter` to check loaded scripts.
- The evaluator's run and indirect call results implement `serde` and `schemars`
  traits for the frame. Output formats still belong to the report and frame code.

The compiler tests check build scripts and library users, including a different
definition with the same name. They also check a generic bound and an external
facade with and without a compiler-selected operation on the nominal type.
