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
keep a doubt open, but cannot prove permission. A factory with no written
operand type, a derive-generated comparison, and an ambiguous route stay held.
A dot call can use the written type of its parameter or local binding.
Implicit formatting without a written operand receipt stays held.

The compiler-backed fixture checks a permitted alias, a direct bypass, a mixed
bypass, an unrelated re-export, and an implementation in another component.
It also checks an inherent dot call and a `Clone` call through a written
parameter type. A permitted operation retains its linked runtime windows.
