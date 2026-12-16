# AD-4021 Keep Python projected writes with their call

This changes the instance check in AD-4011. The Python survey combined
projected classes with literal member names from unrelated calls. It also
missed a replacement when the caller supplied the member in a variable.

Group possible receiver origins by literal member at the call that passes
both. A separate variable can name any member on a projected call result
or its alias. Use the existing alias edges only to withhold evidence.
Keep the wider exposure check for class reads. Eval decides the grant.

Do not match a helper by name or infer the value of a variable. Treating
every pair of expressions as a receiver and member hides `Order.total`
in the shop (#2786). A tuple containing a value is not that value.

This check covers written literal and variable arguments. It does not
resolve arbitrary expressions or unpacked arguments. Shared alias names
can still withhold evidence across scopes.

`tests/test_cli_native_python_receivers.py` checks separate calls, a
different member, literal and variable patches, and keyword arguments.
`tests/test_cli_shop_system.py` checks the written call and the missing grant.
