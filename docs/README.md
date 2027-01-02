# ArchKeel docs

The [CLI reference](reference.md#state-of-main) describes the commands available in
this checkout. The Python engine documentation is at the
[tag 4.0.1](https://github.com/rapiddweller/archkeel/tree/4.0.1/docs).

| Task | Start here |
|---|---|
| Understand, compare and enforce architecture | [Product goals and examples](../PRODUCT.md) |
| Design a change and identify its owner | [Target architecture](../ARCHITECTURE.md) |
| Trace the current data flow, SQLite writes and gaps | [Implementation baseline](evidence/architecture-baseline.md) |
| Map the ship’s plan to the contract, code and responsibilities | [Boundaries, interfaces and evidence](architecture/boundaries-interfaces-evidence.md) |
| Draft a first contract | [Onboard a project](onboarding.md) |
| Open the architecture map and play stories | [Studio guide](explorer.md) |
| Connect an agent to a Studio snapshot | [MCP setup](explorer.md#connect-an-agent) |
| Use the CLI and read its exit codes | [Reference](reference.md) |
| Define a constraint | [Rules](rules.md) |
| Understand missing evidence | [Known limits](known-limits.md) |
| Compare the Python engine and Rust core on DATAMIMIC CE | [CLI timing and call resolution](performance.md) |
| Read what changed | [Release notes](../RELEASE_NOTES.md) |

Eval checks declared constraints. Reports publish its decisions. Read FAIL and UNKNOWN before accepting a change.

For implementation details, see the [engine](architecture/native.md), [shell](architecture/shell.md)
and [Studio](../src/studio/architecture.md). Follow the [contributor guide](../CONTRIBUTING.md). Decision records explain individual choices;
they are an internal archive, not required onboarding. They are history: an old record may name
code that no longer exists.
