# AD-2492: Shared source facts need no language module

## Decision

A source request selects paths without a language namespace.
Its reply uses source and entity identities with evidence, inputs and measured coverage.
The Store validates this closed fact shape through its existing typed admission door.
It requires one observed source per parsed file, not per selected file with a coverage gap.
Language replies retain their current scope, profile, module and package fields.

## Rejected alternative

Do not invent a language or module for a manifest.
Do not add an adapter registry or infer complete collection from an observed file.

## Limit and check

The current closed source kind is a manifest, and its entity kind is a declared deployment.
This port admits facts but does not add a manifest collector or claim an executed deployment.
`a_manifest_entity_keeps_its_source_owner_without_a_language_module` checks the valid
source, absent owner, missing evidence and a corrupt evidence path.
`an_unread_selected_source_keeps_its_gap_without_an_observed_source` checks partial
coverage, a missing parsed source, a missing gap and corrupt counts.
