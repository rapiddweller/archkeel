# AD-4085 Bind derive helper proof to the member inventory

**Status.** Superseded by [AD-4107](ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states). The scan models no derive.

The Rust collector stored proven helper names but did not read them.
A bare type name cannot distinguish two inline modules.

Use the existing AD-424 workspace proof and the module's definition index.
Only a type attribute can defer its own inventory decision. A tuple,
conditional member or unreadable payload keeps its separate hold.
An earlier attribute cannot borrow proof from a later derive.
Keep the derive order in the existing attribute context. Discount a
shadowing name only when distinct imports outside the lexical scope
account for every occurrence. A macro definition can escape its scope.

Build the proof when the collector emits symbols. Reuse the module index
instead of building it again and mutating the scan. Eval compares the
published inventory. No grant changes.

`helper_proof_belongs_to_one_inventory_and_never_clears_a_member_hold`
checks a struct and an enum, missing lock data, separate scopes, shadowing,
attribute order, conditional fields and variants, and a tuple.
