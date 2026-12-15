# AD-4035 Name the provider at the written Rust site

The Python survey reads the Ruff tree. Its library integrity check
imported two Ruff types, two FACTS types and a standard collection
through private imports of the parent. Import these names from their
providers. The parent owns `ClassWrites` and `RUNNERS`.

The `Conformity` and `Window` derives refer to the external `schemars`
crate. Use the same absolute crate path as the other schema derives.
Rust 2018 and later bind this path through the extern prelude.

This changes ArchKeel's own dependencies as written. It does not prove a
relative macro path in another project. AD-2550 still requires the
compiler binding at that site. A shadowed or unproved path stays open.
