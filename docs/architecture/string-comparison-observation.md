# Python construct checks in Marker 6

A Python scan checks each namespace for direct text and bytes comparisons,
`getattr`, `hasattr`, `setattr` and `delattr`. Each uncovered kind gets its
own built-in check, for example `PYTHON-DEFAULT/app/string_literal_compare`.
An existing rule covering the entire namespace keeps its ID. Verification
reports built-in and declared checks separately.

Set `"contract_mode": "structural"` in the root `.archkeel.json` to publish
the five automatic checks as engineering observations instead. Each namespace
keeps all five inventories, even when a declared rule covers the same sites.
Declared rules still decide conformity. An observation never approves a window.
See [AD-4104](decisions/ad-4104-separate-structural-rules-from-engineering-observations.md).

## What fails under a binding check

The collector reads the Python AST. These expressions produce a violation
at the written comparison, even if a different form remains unresolved.

```python
if token < "": ...
if b"ok" in data: ...
if start < value <= "end": ...
if state in ("ready", "done"): ...
match payload:
    case {"state": "ready"}: ...
```

All comparison operators count. A comparison chain yields one fact.
Membership includes direct elements of tuples, sets and lists and direct
dictionary keys. A match records each literal value pattern and each
literal mapping key. An f-string without interpolation counts as a literal.
Two exact forms are no site ([AD-3910](decisions/ad-3910-an-empty-text-check-and-the-entry-guard-are-no-string-dispatch.md)):
`==` or `!=` against empty text (`token != ""`), and `__name__ == "__main__"` in either order
while no binder in the module rebinds `__name__`. A rebound `__name__` or a star import
keeps the guard a site. Each pair of a chain is read alone. `"" == x == "foo"` is a site
because of its second pair. `a == "" == b` has no site. There are no other exemptions for
entry points, parsers or tests in scope.

A literal-keyed dictionary can also select behavior without a comparison. The survey records
a dynamic lookup that feeds a branch or a call when it can follow the written bindings.
Some bindings and `match` subjects can hide a selection; see [known limits](../known-limits.md).

The survey does not execute code. A call such as `parse("ready")` alone
contains no comparison. Unresolved comparisons with named constants,
unresolved membership, and references to comparison methods can keep the
rule UNKNOWN. An attribute such as `State.READY` alone proves no enum
identity. A direct access such as `return order.status` avoids a reflective
lookup. This rule cannot certify that the returned value has an enum type.

## Authorize a boundary

Prefer a typed value at the boundary. When a parser must compare against a
protocol token, add a rule like this to the root node's `rules` array.
Use the actual scan namespace, qualified function and decision record.

```json
{
  "id": "WIRE-STATUS",
  "kind": "forbidden_construct",
  "source": "app",
  "constructs": ["string_literal_compare"],
  "exact_sources": ["app.page.parse"],
  "decided_by": "architect",
  "rationale": "Decode the wire status before passing a typed value to the domain.",
  "provenance": ["docs/wire-status.md"]
}
```

The function or method must resolve uniquely. The exception covers that
construct in its body. It does not extend to decorators, defaults, signature
expressions, nested functions or lambda bodies. It covers every occurrence
of the selected construct within the named body. A module, a class, an
agent decision, a prefix or a multi-construct waiver cannot remove a default.

An applied exception on an otherwise proven rule yields `CONDITIONAL_PASS`
with `kind: exact_source` and the qualified owner in `frame.premises`.
A second violation still yields FAIL. Incomplete evidence can still yield
UNKNOWN. A runtime window needs its own approval. The absence of authored
rules remains a gap even if all built-in checks pass.

See [AD-3617](decisions/ad-3617-marker-6-python-constructs.md).
