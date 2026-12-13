# AD-2645: Reuse Python module binding and import facts

The survey builds the module body bindings once per source. Package lookup, written routes,
target evidence, declarations, and hazards read those same bindings.

The import walk in [AD-2612](ad-2612-read-python-import-bindings-once.md) also supplies the written
origins and loader bindings. Hazards no longer walk the imports to build their own table. Exact
spelling matters: `import a.b` binds `a`, and `import a.b as a` binds `a.b`. Both write the same
dependency edge. Escape and attribute readers use the recorded binding.

The writer and fixed-load tests check the results at the command line. The outside writer fixture
provides a two-source probe for counting module binding and import work.
