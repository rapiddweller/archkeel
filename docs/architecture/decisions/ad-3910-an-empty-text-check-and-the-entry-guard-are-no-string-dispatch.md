# AD-3910: An empty text check and the entry guard are no string dispatch

Status: accepted. Addresses #2649. Updates AD-684, AD-2592 and AD-3617.

## Decision

The Python survey records no `string_literal_compare` site for two exact forms:

1. `==` or `!=` where one operand is an empty `str`, `bytes` or literal-only f-string.
2. `==` or `!=` between the name `__name__` and the literal `"__main__"`, in either order, while no binder in the module rebinds `__name__`.
   A parameter, an assignment or a star import of that name keeps the guard a site.

The survey reads both forms as written comparisons. They add no site and no gap.

Every other form stays a site. This includes `<`, `in`, `is`, a match pattern, a chained pair
that holds a text operand, and `x == "" or x == "ready"` (the second pair is a site).
`mode == "__main__"` and `__name__ == "other"` stay sites.

## Reason

A value tag names a case: `kind == "type_a"`. An empty text names no case. It asks if a value
is absent. The entry guard asks how Python started the module. It selects no domain case.
The rule exists to find control that a typed value should carry. These two forms are
never that control.

The exemption is by syntax only. It has no allowlist, no path match and no option. The survey
does not prove the type of `x`. A separator, prefix, extension or wire key check is still
a site, because the survey cannot tell it from a tag. An owner moves such a check into a
typed value, or records an exception with a reason.

A chain is read pair by pair. `"" == x == "foo"` is a site (second pair). `a == "" == b` is not.

## Before and after

| Source | Before | After |
|---|---|---|
| `x == ""` | site | no site |
| `__name__ == "__main__"` | site | no site |
| `mode == "fast"` | site | site |
| `x == "" or x == "a"` | site | site (second pair) |

## Checks

`support_tests.rs` has the exempt forms and the counter-examples above.
`tests/test_cli_python_profile_limits.py` shows PASS and FAIL through the CLI.
TypeScript is out of scope and is unchanged.
