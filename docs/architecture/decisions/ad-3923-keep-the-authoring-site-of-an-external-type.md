# AD-3923 Keep the authoring site of an external type

For #2614, use the external type from AD-3614 at the provider:

```json
{"kind":"external","name":"PythonRandom","reference":"random:Random"}
```

Consumers use the declared name. They do not publish `random` or grant its members.
Eval checks the provider declaration against the imported class identities once.
Missing evidence holds the declaration. It does not hold an independent layout rule.

The reader reports the type index and the expected reference form for a malformed item.
Eval keeps the provider directory with the reference pointer. Core uses both in the finding key.
Otherwise, equal references at the same index in two files overwrite one another.
