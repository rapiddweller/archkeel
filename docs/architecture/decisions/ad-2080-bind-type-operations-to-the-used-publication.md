# AD-2080: Bind type operations to the used publication

**Status:** Accepted by the lead. Amends AD-1136 and AD-1185.

A `module:Type` port publishes the nominal type and its inherent methods and
trait implementations within the component that owns the type. This includes
operations such as equality, `Debug`, and `Clone` when the caller reaches the
type through the permitted route. An implementation in another component
needs its own `requires` entry. No port entry changes.

The compiler selects the implementation. A separate receipt binds the written
operand to its nominal type. The typed HIR expression and MIR call must have
the same span and callee. Follow the actual written type path, including any
alias. Every build must agree on the receipt. Keep the physical implementation
edge for cycle, drift, and forbidden-dependency rules.

A direct or mixed bypass still fails. A module-level list of re-exports can
keep a doubt open, but cannot prove permission. Each operand needs its own
written route. Both sides of equality must prove the same path. A path must
end at the nominal type or its struct constructor.

A dot call without arguments can use the written type of its parameter or
local binding. A call with arguments stays held because the receipt does not
bind those arguments. An inferred local or capture, a temporary, a method
result, implicit formatting, and a derive-generated comparison stay held.
A field projection also stays held, even when the holder has a permitted type
and its declaration names the field type. The holder route does not prove the
route of the projected value.

The compiler-backed fixture checks a permitted alias, a direct bypass, a mixed
bypass, an unrelated re-export, and an implementation in another component.
It also checks an inherent dot call and a `Clone` call through a written
parameter type. A permitted operation retains its linked runtime windows.
