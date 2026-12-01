# AD-2150: Count compiler-proved receiver uses in interface hygiene

## Context

A Rust caller can use the concrete type of a value without importing its name.
A getter can return the value, and a local, pattern, or closure can bind it.
Interface hygiene currently sees no use of that type's public entry.

## Decision

Keep the sole crate-root publication of a compiler-selected inherent receiver.
The compiler checks the receiver definition and the crate's public names.
A second public name, including a public alias in a child module, prevents this proof.
The compiler normalizes alias targets before it checks for a second name.
An unresolved alias withholds proof for the crate because it can name a receiver.

The receipt belongs to the existing selected-call record.
It must agree in the production facts for every verified build.
The caller must also have a proved written import through that crate root.
Interface hygiene counts the exact published name, including a renamed export.
The receipt adds no import, dependency, or permission to call the implementation.

## Alternatives and limits

- A callee file or a type spelling does not identify a receiver or its publication.
- A new input edge would let the use-only receipt affect direction and cycle rules.
- An unresolved call, a test-only call, or a call with multiple public routes leaves the hold.

## Check

The compiler fixture in `tests/test_cli_native_rust_binary_use.py` exercises a getter
and an inferred local. It also checks unused, test-only, same-name, ambiguous, and
dynamically dispatched cases. Plain and projected aliases keep the hold for their
target. An unresolved projection also keeps the hold; an alias to a primitive does not.
