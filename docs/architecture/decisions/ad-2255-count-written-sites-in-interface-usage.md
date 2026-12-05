# AD-2255: Count written sites in interface usage

## Context

AD-2190 records compiler-resolved written entries for interface doors.
Interface hygiene can report those same entries as having no proved use.

## Decision

Count a written entry as a use when its compiler binding is unique in its configuration.
The source and target must belong to different components of the selected model.
Use the existing written-site inventory. Do not add a dependency edge.

## Alternatives and limits

A second collector would duplicate the compiler proof.
An unresolved binding does not prove a use.
Test-only sites are outside the production inventory.
An outside-mount site does not prove a use in this change.

## Check

`tests/test_cli_native_rust_binary_use.py` checks a written use, an unused entry,
and a test-only use.
