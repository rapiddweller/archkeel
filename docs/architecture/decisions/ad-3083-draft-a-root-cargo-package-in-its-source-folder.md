# AD-3083: Draft a root Cargo package in its source folder

Status: Accepted.

## Context

A Cargo workspace can have a package at its root. The root contract already uses
`.archkeel.json`, so the writer cannot add a second component at `.`.

## Decision

Draft the root package component at `src/`. Draft each workspace member at its own
folder. The repository root retains files outside these component folders.
The draft authorizes no responsibility or dependency.

## Alternatives and limits

A second root node would overwrite the repository node, so it is not safe.
If an explicit library or binary target lies outside `src/`, refuse and ask the user
to write the contract by hand. A missing or linked `src/` also stops the draft.

## Verification

`tests/test_cli_auto_init.py` checks both forms of the workspace member list,
both root folder names, a linked path to the root, and a library target outside
`src/`. It checks ownership for every file selected by the draft scan.
