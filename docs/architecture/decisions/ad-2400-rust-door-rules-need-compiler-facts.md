# AD-2400: Rust door rules need compiler facts

## Context

Rust door rules need the compiler to resolve written sites. Missing capability and missing
project evidence have different meanings under [AD-2260](ad-2260-doors-and-windows-the-one-model.md),
rules 5 and 14.

## Decision

Refuse `complete_requires` and `interface_boundary` at contract load when compiler facts are not
configured. The refusal names the affected rules. When facts are configured but collection fails,
keep the affected rule UNKNOWN and report the typed cause in `WrittenSites.unavailable`.

## Consequences

Refusal prevents a contract from claiming a check that cannot run. UNKNOWN preserves the distinction
between a supported check and missing evidence. Neither case is a PASS.
Treating a configured collection failure as a contract error would hide a project-specific failure.
`tests/test_cli_native_rust_capability.py` checks the refusal and the missing-evidence cases.
