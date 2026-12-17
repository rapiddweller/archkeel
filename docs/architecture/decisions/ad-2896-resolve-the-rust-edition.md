# AD-2896: Resolve the Rust edition in the manifest

**Status.** Proposed for review. Amends AD-4412.

An omitted edition selects Rust 2015. Only `edition.workspace = true` reads the
workspace year. A member can specify a different edition.

The manifest converts the year once. The module walk and derive proofs use the
same edition. The analyzer converts that value to its own type. An invalid year
or a missing inherited year gives a manifest problem. The analyzer declines a
graph with an unknown root edition. It cannot safely choose how to parse the file.

The worker sends the edition through the external `::serde` crate. Both derives
name that provider explicitly (AD-4035). Relative macro paths still need proof
of the binding at the written site (AD-2550).

`crates_tests.rs` checks omission, inheritance, overrides and unsupported years.
