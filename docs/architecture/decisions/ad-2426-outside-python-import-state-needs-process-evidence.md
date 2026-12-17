# AD-2426: Outside Python import state needs process evidence

The owner decided this on 2026-12-02. This decision supersedes AD-2412.
Amended by [AD-2087](ad-2087-a-key-read-of-the-import-tables-is-no-import-system-site.md): a
single membership test and a loop over `sys.modules` or `sys.path` through the sole `import sys`
are no import-system site.

An outside import-system site has unknown process reach unless the scan proves that reach.
It is a coverage gap, not an observed window. The affected rules and the window inventory
stay UNKNOWN. An in-scope import-system site stays a window.

The scan request does not record the runtime `PYTHONPATH`, so a written import alone cannot
prove which outside file Python loads.

The alternative marks every outside site as a window. It claims that the scanned process can
reach code without evidence. Another alternative ignores the site. It can hide a window.

`tests/test_cli_native_python_imports.py` executes the outside import and checks both scopes.
`native/wire/src/worker_tests.rs` checks that the window-coverage gap survives transfer.
