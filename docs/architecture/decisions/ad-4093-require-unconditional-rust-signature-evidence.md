# AD-4093 Require unconditional Rust signature evidence

The Rust collector read a method even when `#[cfg(any())]` removed it.
An operation bound to `module.Type:method` then passed S8 without the
method in any build. The same defect occurs without a same-name field.

The Rust syntax walk now checks the existing attribute rules before it
records a signature. The check includes the enclosing `impl`, trait,
foreign block and inline modules. The module tree supplies the file gates.
Keep the definition and its source when a gate can remove or rewrite it.
Withhold the signature so Model reports incomplete evidence to Eval.
This does not prove which conditional items exist in a particular build.

`test_operation_needs_an_unconditional_method` checks a disabled method,
a disabled implementation and a conditional attribute. A lint on the
implementation and an inline hint on the method retain the signature.
