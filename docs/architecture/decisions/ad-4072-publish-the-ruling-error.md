# AD-4072 Publish the ruling error

The owner approved `BuildError` and `Unexplained` on the Report interface.
`render_ruling` returns a typed error for a duplicate rule, a reason mismatch
or a verdict without a supporting row. Core formats the error for delivery.
Formatting does not make the error type `text`.

Publish both existing types at the crate root. Keep the variant checks
and the same refusal messages. No consumer gains a member grant.
