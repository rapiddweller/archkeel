# AD-3524: Grant only the alias binding

**Status.** Owner decision, 2026-12-12. This changes the marker-6 grammar in AD-3405 for #2602.

**Problem.** A type alias publishes a binding. A record describes fields. An opaque declaration checks hidden fields.
Neither models the alias itself. A module permission would admit sibling names.

**Decision.** Declare the exact local binding at the provider.

```json
{"kind":"alias","name":"Element","binding":"app.input.xml:Element"}
```

Add the following entry to the consumer's grant for that provider.

```json
{"component":"input","rationale":"Name the XML element.","through":[],"uses":[{"type":"Element","members":[]}]}
```

The alias has no methods or fields. A signature reference alone gives no alias grant.
The reader rejects a nonempty member list. Eval checks the alias kind at its own binding.
The grant does not authorize the underlying type, a constructor or its members.
Keep runtime behavior and signature checks separate.

**Evidence and limits.** Use the existing symbol relation and Python declaration reader.
A sole explicit Python `TypeAlias` with a name, dotted name or written subscription supplies alias evidence.
For example, the subscription in `Reader: TypeAlias = Callable[[Path], bytes]` is written without evaluating it.
This checks the binding, not whether the target expression denotes a valid type.
An implicit assignment such as `Items = set[str]` is insufficient.
A computed prefix, argument or index keeps the binding undecided. An unread or replaced binding also remains undecided. A proved class at the alias binding fails.

The linked Python collector tracks direct calls, member access and indexing on a uniquely imported name.
Any such operation prevents an alias-only grant from covering that import, including mixed use.
Ambiguous local bindings or missing collector evidence leave the grant undecided.
A bare value used as a decorator, a class base or an assignment can escape. Keep it undecided.
The binding evidence stays off the wire. The collector does not follow indirect operations.

**Checks.** `alias_grants_cover_only_proven_local_bindings` exercises the collector, native grant and rule.
`an_alias_needs_an_explicit_grant_and_exposes_no_members` checks signature-only access and forbidden members.
