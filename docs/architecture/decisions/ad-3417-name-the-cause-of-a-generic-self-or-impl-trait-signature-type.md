# AD-3417: Name the cause of a generic, `Self` or `impl Trait` signature type

**Status.** Proposed by the Data owner. It amends AD-3243 for Rust signature types before Facts 15 ships.

**Problem.** The compiler driver wrote the cause `hidden` for every type parameter, for `Self` in a trait and for
`Self` in an impl. It dropped the children of `impl IntoIterator<Item = Self>` and of `T::Output`. Studio showed
"hidden generic binder" for all of them, and `Self` in an impl had no link to its type.

**Decision.**
1. `Self` in an impl names the implementing type. If that type is a local struct, enum or union, the binding links
   its definition exactly like a written name. A foreign type is `imported`. Any other form is `unsupported_form`.
2. A type parameter is `unproven` with the new cause `generic_parameter`. `Self` in a trait definition is `unproven`
   with `trait_self`. A projection (`Self::Item`, `T::Output`, `<T as Trait>::Output`) is `unproven` with
   `associated_type`. The cause `hidden` stays for the Python collector (a class-body name hides the name).
3. `impl Trait<A, Assoc = B>` with one trait bound is an `applied` shape: the trait is the head; the written type
   arguments and the types of the equality constraints are the children, so each link inside stays reachable.
   More than one trait bound is `unsupported_form`.
4. The Publisher states `type_resolution` for a callable: `complete` (each written type has a shape and no name is
   unproven), `partial` (each has a shape and at least one name is unproven) or `unpublished` (the signature text is
   not complete, or a written type has no shape). `signature_complete` keeps its meaning: the signature text is
   complete. Whether a signature conforms to a contract is not a Facts property; the evaluation decides it.
5. Studio shows the cause from the binding and does not reconstruct type semantics.

**Protocol.** Three values are added to the closed `Unproven` vocabulary and one optional key to the published
symbol. Facts 15 is not merged yet, so both belong to Facts 15; the frame schema stays `archkeel-core-frame-2` and
admits the new optional key. If Facts 15 ships first, this change needs its own version.

**Rejected.** A new Facts field for type resolution: it is derived from the shapes. A Studio-side reading of the
written text to guess `Self`.

**Check.** `native/rust/src/collect_reach_tests.rs`, `native/report/src/explorer_tests.rs`,
`native/facts/src/type_shape_tests.rs`; the real driver through `make rustc-facts-e2e`.
