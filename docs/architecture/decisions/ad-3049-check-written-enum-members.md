# AD-3049: Check written enum members

**Status.** Proposal.

`complete_requires` must check a written variant against the selected grant. The
Rust compiler resolves the variant, but the collector used to keep only the
enum binding. The written site then passed as a type reference.

The compiler collector keeps the selected member and the type binding in one
written entry. For a glob, the compiler states which names the import supplied.
Model joins the type binding. Eval checks a member against the grant's list,
including an inherited list. A selection without a proven name gives UNKNOWN
if the grant lists members. Transport and indirect type rights keep their
existing result. A type reference alone selects no member.

This adds compiler evidence on request, as in [AD-2190](ad-2190-rust-doors-read-written-compiler-sites.md).
The collector uses the compiler's existing resolutions. Eval does not resolve
names or infer a member from a type reference. An operation that identifies
only a module does not preserve the exact type name reached by a re-export.

`test_enum_variant_grants` checks the verdict with Rust and Python sources.
