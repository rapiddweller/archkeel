# AD-4011 Separate written Python access from owner stability

The syntax of an attribute writer belongs to the Python survey. Module
uses and class writes both read it. Module uses must not depend on class
analysis, which itself reads namespace aliases from import statements.

The Python member index used the stability of a method as the only evidence
for a written access (#2786). Storing `Session.internal_reset` on another
class hid the original read. Passing an `Order` instance to `save` hid
`total` on the declared return type of `load`.

Use the existing alias edges to distinguish the class itself from a method
value or a call result. Direct exposure through an alias or `page.__class__`
still withholds the owner. Use only a sole plain class or a verified
dataclass for this additional evidence. Keep the full escape
check for signatures, inventories and library objects (AD-3981, AD-3990,
AD-3991).

An escaping call result can expose the class of any argument. Follow the
origins of positional and keyword arguments for class access. Checking the
spelling `type` misses aliases and functions that return an argument's class.
Applying the same veto to every instance loses the declared return type in
the shop when code passes `render_order(order)` to `print`.

For instance access, retain the write checks. An opaque call can also take
a class and a literal member name, as in `patch.object(project(p), 'read', f)`.
Withhold that member on a potentially exposed class. The scan combines
possible origins and literal arguments across scopes. Unrelated calls can
thus withhold evidence. This does not resolve computed names or prove
the effect of an opaque call.

A write to the same member name can hold a call. It does not erase a read
on a separately resolved class. Keep receiver writes and unknown lookups
undecided. A declaration identifies a written dependency. It does not prove
the identity of a callable at runtime. Eval alone checks the grant.

Do not infer targets in Eval or change the shop fixture. Neither change
repairs the lost Python evidence. The receiver and shop CLI tests check
both missing grants, the later call, alias writes and decorator replacement.
`class_writes_tests.rs` checks direct exposure and factory projections.

The alias reader owns the operand rules for builtin type checks. The write
visitor owns stores. This removes both reverse dependencies in the Python
survey (#2798). `Sites` combines the evidence from each module.
