# AD-2450: Match Rust closure windows within their configuration

## Context

The collector combines indirect call sites from several compiler configurations. A window in one
configuration does not prove a window at the same source location in another configuration.

## Decision

Remove a written closure gap only when a verified indirect window names the same configuration,
source module, file, line and column. Keep the existing combined window inventory for the report.

## Consequences

Keep the gap when the configuration, source module or verified witness is missing. Do not infer a
match from the combined inventory. The `rustc_facts_windowed` tests check the separate
configurations, the same-configuration match and the missing-witness controls.
`test_cli_native_rust_closure_doors.py` builds a feature matrix with a gap in the default build and
a window at the same location in the feature build.
