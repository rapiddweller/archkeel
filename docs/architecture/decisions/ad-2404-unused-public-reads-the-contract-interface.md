# AD-2404: `unused_public` reads the contract interface for Python

## Decision

For a language whose visibility is a naming convention (Python), `unused_public` checks the entries of each component's `public` list. A symbol entry selects that symbol. A module entry selects each public name of that module. A user in the same component does not count (AD-2260 rule 4, contradiction #19).

A listed entry that the collector does not state holds the rule at UNKNOWN and names the entry.

The Python collector states module constants, other plain module bindings, and re-exports (`from m import X as X`, or a name that a literal `__all__` lists).

Rust and TypeScript keep the language visibility. Their change waits for compiler declarations (after 5.0).

## Rejected alternative

Check every name without a leading underscore. That makes a second interface beside the contract and reports names that only one component uses.

## Contract change

Five TypeScript collector entries had no user in another component and leave the native `public` list: `pytext:decode`, `source_input:is_script_root`, `source_input:WALK_ROOTS`, `source_input:FRAME_ROOTS`, `tree.nodes:each_child`.

## Checks

`tests/test_cli_contract_public_users.py`.
