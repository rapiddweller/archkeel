# AD-2412: Outside import-state sites remain windows

Superseded by AD-2426.

A Python file outside the scan can change the import state of the scanned modules.
The collector keeps each observed import-system site as a window with an effect on every module.
For example, `sys.modules[name] = replacement` can change which module an import returns.

The collector does not infer a site from dotted words in a file.
It uses the existing Python hazard resolver to find an import-system site.
The window keeps the file and line of that site.

The census test executes each loader plant with CPython.
`outside_tests.rs` checks direct, aliased, and imported import-state names.
The foreign-name loader control keeps its PASS when it does not touch import state.
