# AD-2352: Count written operation owners in interface usage

## Context

The interface door checks the compiler owner of a written field or method operation.
The usage counter reads the same inventory, but counts only named paths.
It reports an unknown use when an operation is the only use of a published type.

## Decision

Count a compiler-resolved operation through the existing written-site inventory.
The source and publication must belong to different components.
The operation and its publication must refer to the same compiler identity.
Count the publication only when the operation identifies one listed name.
An ambiguous publication does not prove which name the caller uses.
Test-only sites remain outside the production inventory.

## Check

The written-site unit tests check matching and ambiguous bindings.
The Rust fixture checks a production field operation and a test-only operation.
