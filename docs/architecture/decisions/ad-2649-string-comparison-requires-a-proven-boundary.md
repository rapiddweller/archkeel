# AD-2649: String comparison requires a proven boundary

Status: accepted. Addresses #2649. Updates AD-3910.

## Decision

The Python string comparison rule finds written string-driven selection. A literal value alone
does not establish that a comparison belongs to a protocol rather than a domain.

| Candidate | Decision | Reason |
|---|---|---|
| `__name__ == "__main__"` | Accept the existing entry guard. | It names Python's module entry point when the module has no binder for `__name__`. Other comparisons remain findings. |
| `sys.platform` or `os.name` | Reject an automatic exemption. | A written attribute does not prove that the name still refers to the standard module or that the attribute is unchanged. |
| An audit hook's event parameter | Reject an automatic exemption. | Registration does not prove that every call to the function comes from the audit system. |
| `"-"`, paths and JSON keys | Reject a new automatic exemption. | The same value can select a domain case. |

Consumers fix code that the rule reports as a violation. A variable named `platform` is not
proof of a standard-library value. A comparison
of `__name__` with `"worker"` remains a finding.

The existing empty-string exemption in AD-3910 is unchanged. Whether an empty string can select a
domain case is an open question for a separate decision.

Literal-keyed dictionaries can also select behavior without a written comparison. The rule must
not report PASS when such a selection drives a branch.
An explicitly written fixed key does not select among string cases.
The survey reads branch conditions and assignment values before it changes the binding state.
It reads each tested operand of `and` and `or` as a condition. The last operand supplies the result.
The lexical scope decides which binding a lookup reads. A module-wide name count cannot do this.
The survey collects direct assignments before it reads nested functions. It reads local writes in execution order.
Function definitions, class definitions and named imports replace the previous binding in their scope.
The visitor reads the definition header before it replaces the binding.
Pattern captures replace the binding before the guard. Exception targets replace it after the exception type.
Type parameters hide an outer binding only in the generic declaration.
The collector keeps one comparison fact per start position and retains each distinct evidence range.

## Checks and limits

The Python collector and `tests/test_cli_python_profile_limits.py` exercise the boundary and
`tests/test_cli_python_string_dispatch.py` checks dictionary dispatch. The collector does not
execute Python or establish arbitrary run-time value flow. Issue #2705 tracks missed selections
in assignment expressions, match subjects, class bodies and code that changes a binding.
`docs/known-limits.md` lists each strict xfail. This decision does not change TypeScript.
