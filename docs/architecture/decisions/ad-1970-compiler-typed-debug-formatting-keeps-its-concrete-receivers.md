# AD-1970: Compiler-typed Debug formatting keeps its concrete receivers

Rust's `Debug` derive passes fields through temporary trait objects. A temporary with a
known source does not need every `Debug` implementer in the caller's reach.

Under the `rust_type_reach` premise, the driver records the normalized type of each
`new_debug` or `new_display` argument and each `Debug` field coercion in a built-in derive.
The caller, expansion site and MIR slot identify a record. The build line binds the
configuration. A merged record keeps its original Cargo unit.

The driver resolves each formatter. It follows fields in a built-in derive and the
elements of reviewed standard-library formatters. A local custom `Debug` body can prove
a leaf when its only operation is the compiler-resolved `Formatter::write_str` on a
literal. The ordinary type reach still accounts for the writer of that formatter.
An erased type, unresolved parameter, unreviewed body or unproved site stops the proof.

The filter removes a module's `Debug` root only when all units and configurations prove
its origins. It checks that ordinary reach still includes each selected formatter
receiver. An independent route through a field, generic instance, foreign value or
other trait stays. A retained pair can cite the first open `Debug` hop and its
configuration in the compiler detail.

We rejected a global cut of `Debug`: a public caller can supply a trait object, and
dropping a trait object can run its destructor. We also rejected counting an explicit
placeholder with a concrete type as a proof of its formatter body. The driver does
not follow custom helpers or generic instances. It stops deep or recursive trees.

`tests/test_collector_false_pass_rust_debug_formatting.py` checks an external box,
its drop, a trait reference, two instances of a generic, a custom formatter with
nested erasure or a callback, and a feature-dependent field. A built-in derive and
a custom literal formatter check the concrete case.
