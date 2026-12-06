# AD-3242: Link Rust signature types in Discovery

Status: accepted. The owner asks Discovery to show measured Rust signature links before a UML target exists.

## Decision

The existing rustc driver reads the written signature positions of functions and methods.
It records the compiler binding of each supported path, including a path to the same module.
A verified compiler receipt names the source location of the type and, for a workspace definition, its declaration.
The Rust Collector joins these locations to the position evidence and definition IDs that it already publishes.
It requires the written position text to agree. Different bindings at one position give `not_sole`.

The existing type shape keeps the written text, including references and slices.
An applied shape gives the head and the written type arguments.
A defined binding keeps the qualified name and, when proved, the definition ID.
The Rust claim check refuses a defined binding without a matching type definition.
The compiler diagnostic item for standard `Result` identifies the second return argument as the error.
A same-named local type does not identify an error.

Discovery can request the existing compiler checks when the operator permits builds.
There is no UML target or architecture verdict on this path.
The check uses the same receipts that Verification uses. The contract still controls Verification's requirements.

Facts 15 identifies a linked Rust reply with these shapes. Store writes Facts 16 when it saves that reply.
Facts 13 and 14 retain their earlier formats. Producers without these shapes retain their earlier reply versions.
An older saved reply can still be read. An archive does not gain linked authority.

## Alternatives and limits

A join by type name cannot distinguish two definitions with the same name. A second resolver would duplicate rustc.
The Publisher and Studio can display the binding and error index. They must not derive either from the written text.

The Collector does not link primitive, external or standard-library types to project definitions.
Generic binders and `Self` remain unproven. Lifetime and const arguments remain in the written text.
Unsupported forms, macro-generated positions and positions with no verified receipt do not get a link.
If the compiler check fails, each captured type stays `missing_compiler_evidence`.
The receipt inventory gives the cause of the failed check.
Coverage only extends to the admitted build configurations and the definitions in the scan.
This decision does not add fields, trait implementations, alias expansion or error propagation facts.

## Checks

The driver fixture checks a local path, a generic binder, an external type and both forms of `Result`.
The Collector fixture checks two different bindings at the same site and rejects a dangling definition ID.
It also checks an unresolved type path after a failed compiler check.
The Store fixture checks that the new versions retain the shape and the earlier version refuses it.
