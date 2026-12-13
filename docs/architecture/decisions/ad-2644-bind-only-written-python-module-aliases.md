# AD-2644: Bind only written Python module aliases

Superseded by [AD-2662](ad-2662-keep-python-assignment-values-open.md).

This decision narrows [AD-2614](ad-2614-keep-python-writes-through-local-aliases.md).
`p = pub` can name a module when `pub` is an unambiguous written import. The assignment
names that import binding directly. It does not evaluate the value of an expression or follow
an assignment chain. The binding is a door under [AD-2260](ad-2260-doors-and-windows-the-one-model.md)
rules 6 and 10. A write through it is still a window.

One written re-export can supply the module import. An open provider or ambiguous import
leaves the escape in place. The alias reader does not follow further re-export hops.
The writer test checks two stores through the alias. Approval of one leaves the other open.
