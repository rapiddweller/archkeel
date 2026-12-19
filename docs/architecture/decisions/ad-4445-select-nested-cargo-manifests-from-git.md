# AD-4445 Select nested Cargo manifests from Git

An invalid manifest in an ignored directory could disable a valid Rust
workspace. The runner now uses the same Git listing as project discovery
for nested manifests and Rust sources. It selects tracked and unignored
files under the scan roots and respects excluded directories. The collector
uses this list to find files. Explicit Cargo targets and modules can still
refer to other files in the project. A failed Git listing leaves
metadata unavailable. If Cargo rejects one manifest, the runner keeps
the targets Cargo confirmed for other workspaces. The collector and
entry point list report the rejected file. If all queries fail, the
metadata is unavailable.

The nearest enclosing manifest still establishes the workspace. Cargo
decides membership, dependencies, targets and editions. Only Cargo can
apply workspace inheritance. This replaces the edition reader in
[AD-4412](ad-4412-rust-analyzer-navigation-without-a-build.md).
The runner reads only the patch and replacement tables from Cargo.toml.

Only the standalone test oracle can receive an unpacked tree without Git.
It lists files directly. The runner tests in `cargo_metadata_tests.rs`
cover ignored, excluded and admitted invalid files and independent workspaces.
