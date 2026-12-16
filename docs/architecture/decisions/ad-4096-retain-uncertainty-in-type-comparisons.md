# AD-4096 Retain uncertainty in type comparisons

Eval must not discard generic lifetime arguments before comparing Rust
types. A local `HashSet<'a, String>` does not have the written shape
`HashSet<String>`. Reference lifetimes still leave the referent unchanged.
AD-4068 compares written annotations. It does not prove library identity.

Python cannot assume that a base stays private without an explicit
metaclass. Another base can receive the entire tuple through
`__mro_entries__`. The collector treats multiple bases as an escape.
This can withhold evidence for harmless mixins. A name list cannot prove
that a mixin is harmless.

The Rust annotation test checks the extra argument and reference lifetimes.
The Python implicit dispatch test checks both orders of the bases.
