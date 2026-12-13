# AD-3502: Keep access decisions at their sites

**Status.** Proposed.

An unresolved member reference holds the `complete_requires` rule. The access
publication keeps the proof for other sites in the same component. Eval holds
covered access rows that share evidence with the unresolved reference and keeps
the reference's fact ID when the collector publishes one. A missing profile
receipt or a reference without site evidence still holds the component.

A component-wide hold for a located reference hid proven re-export accesses in
Studio and MCP. Both surfaces read the access decisions from Eval.

`tests/test_cli_native_python_imports.py` crosses a facade with a granted and an
ungranted member beside an unresolved call. Both cases keep the registry access
covered. The rule reads UNKNOWN for the granted member and FAIL for the
ungranted member.
