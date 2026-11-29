# AD-1670 An exact boundary allowance reads a container depth and a proven alias

**Status.** Accepted. Fixes #2220 and #2222. Amends AD-550. Found in rapiddweller/datamimic#808.

**Reason.** The native `boundary_types` reading applied only a plain allowance for the position itself.
A `container_depth` selector was never read, so `list[tuple[object, ...]]` and `list[dict[str, object]]`
stayed `allowance_not_read`. A type alias gave `unresolved_name`, so a consumer had to write the type
out at the boundary.

**Decision.**
1. An allowance with an empty `field_path` and no other selector than `container_depth` removes the broad
   leaf (`object` or a mapping) at that depth. An absent depth means 0. A collection or a mapping adds one
   to the depth; a union does not. The allowance matches only when the qualified name, the position and
   the full annotation text are equal. When two broad leaves have the same depth, it removes none.
2. The collector writes the form of an alias body as `Wrapped::Alias` in the `standard` facts, beside the
   forms of decorated definitions. It does so for `NAME: TypeAlias = ...`, `type NAME = ...` (no type
   parameters) and `NAME = <subscript or union>`, and only when one plain statement of the module body binds
   `NAME` (`Bound::sole`). A plain assignment counts only when the body reads as a type. An alias gets no
   symbol record, so no other rule (public-has-a-user, interface) sees a new symbol.
3. The judge reads a name that reaches such a record through the body, at the depth of the name. An alias
   that another module defines resolves when the one plain import chain reaches one definition, as for a
   class. A standard library name in the body counts under the premise `standard_library_unchanged`.
4. A leaf of a dataclass field is never broad for an allowance: the walk restarts the depth and the
   allowance reads no `field_path`.

Everything else is as before and keeps its verdict: a reassigned, conditional, loop-bound or dynamically
written alias, a cycle, a generic alias and a body that is not a type stay `UNKNOWN`.

**Limit.** The allowance names the written annotation (`list[Row]`), not the alias body. A changed body
that keeps one broad leaf at the same depth keeps the grant; any other change shows as a new violation or
as an allowance that matches no leaf. `alias_body`, `mapping_depth`, `literal_mapping_arm` and
`native_mapping` are still not read. Not done.

**Counter-examples (`tests/test_cli_boundary_allowance_depth.py`).** Wrong depth, no depth, wrong
annotation, another position or name, two broad leaves at one depth, a changed alias body, a reassigned,
conditional, loop-bound, dynamically written, cyclic, generic or non-type alias, an alias that code writes
after the import, a root allowance with a dataclass field, and `typing.Dict` in a body without the premise.
