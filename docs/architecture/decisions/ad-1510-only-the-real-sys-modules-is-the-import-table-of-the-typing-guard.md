# AD-1510 Only the real `sys.modules` is the import table of the typing guard

**Status.** Accepted. Issue #2240 (cause 2 of 5). It narrows [AD-568](ad-568-narrow-the-typing-factory-proof-to-the-statements-that-can-replace-a-factory.md).

**Reason.** The guard of AD-568 withholds the typing and class proofs for the whole scan when a statement can replace a standard library name. It took each name `modules` and each attribute `.modules` for `sys.modules`. In CE a local `modules: dict[str, str] = {}` in `expression_globals.py` (two writes, one delete) withheld the proofs of the whole repository: 13 hits in one file, and every call of a class stayed unproven.

**Decision.** The import table is (`survey/uses_typing_guard.rs`):
1. `X.modules` for any receiver `X`. The receiver can be `sys` under another name, `importlib.import_module("sys")` or `sys.modules["sys"]`, and the survey cannot tell these from an object that has a `modules` field. This part of the rule is the one of AD-568 and stays.
2. A name that the module binds by `from sys import modules [as N]` or by `from sys import *` (the star import binds `modules`).

A local dict or a parameter named `modules` is none of these: this is the change. The guard keeps its write forms (a subscript store or delete with a computed key or a typing key, `update`, `setdefault`, `pop`, `popitem`, `clear`). It adds two rules so that the narrower name rule opens no path:
- A **bare use** of the table is a hit: `m = sys.modules`, `f(sys.modules)`, `sys.modules = d`. A read form is no bare use: `sys.modules[k]` as a load, `k in sys.modules`, a loop over it, `.get`, `.keys`, `.items`, `.values`, `.copy`, and a mapping reader such as `len`.
- A bare use of the name `sys` is a hit (`t = sys`, `getattr(sys, "modules")`), and so is a bare use of `sys.__dict__` (`namespace = sys.__dict__`: `modules` is a key of it). `sys.attr` is no bare use.
- A read that takes the table or `sys` **out of a mapping** is a hit: `sys.__dict__["modules"]`, `vars(sys)[key]` (a computed key could be `modules`), `.get("modules")` or `.get(key)`, `.items()`, `.values()`, `.copy()` on the namespace of `sys` (or of a receiver that is no plain name), `sys.modules["sys"]`, and `import_module("sys")`. A literal key other than `modules` and the key reads `keys()` and `in` are no hit. Without this the name that receives the table is not tracked (`table = sys.__dict__["modules"]; table[k] = v`).

**Counter-examples that run** (`tests/test_cli_python_modules_table_guard.py`, each plant also runs under CPython and writes the real table): an alias, `from sys import modules` with and without alias, `from sys import *`, `import sys as s`, a function whose parameter is named `modules` and gets `sys.modules`, `sys.modules = {...}`, `namespace = sys.__dict__` with `namespace["modules"][k] = v`, `getattr(sys, "modules")`, a copy `there = sys`, `importlib.import_module("sys")` bound to a name, `sys.modules["sys"]` bound to a name, and `importlib.import_module("sys").modules`. Each one withholds the proof (UNKNOWN). A local dict named `modules` keeps it (PASS). Codex found the `sys.__dict__`, the star-import and the namespace-extraction forms.

**Limit.** A write through a name that holds the table without `.modules` or a bare use in this module (a table that another module hands in as a parameter and that this module never names) is not seen. This was already true for each other name than `modules`. A read of `sys.modules` makes its module hazardous (AD-450), as before.
