# AD-4445 Select nested Cargo manifests from Git

An invalid manifest in an ignored directory could disable a valid Rust
workspace. The runner now uses the same Git listing as project discovery
for nested manifests. It selects tracked and unignored files under the
scan roots and respects excluded directories. A failed listing leaves
metadata unavailable. A failed Cargo query still names the error.

The nearest enclosing manifest still establishes the workspace. Cargo
decides membership, dependencies, targets and editions. Only Cargo can
apply workspace inheritance. This replaces the edition reader in
[AD-4412](ad-4412-rust-analyzer-navigation-without-a-build.md).
The runner reads only the patch and replacement tables from Cargo.toml.

Only the standalone test oracle can receive an unpacked tree without Git.
It lists files directly. The runner tests in `cargo_metadata_tests.rs`
cover ignored, excluded and admitted invalid files and independent workspaces.
