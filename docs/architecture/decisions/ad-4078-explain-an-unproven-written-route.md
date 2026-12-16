# AD-4078 Explain an unproven written route

The generic import diagnostic hid why a known Rust method stayed undecided.
When the defining route has no grant but another binding matches a grant,
keep that distinction in Eval. Report it on the existing access decision.
A matching type path proves neither the written route nor member permission.
Do not use the other binding as a fallback.

The parent import test checks the reason and the exact child call.
An explicit child import still proves the route. An unknown grant alone
cannot support the new explanation.
