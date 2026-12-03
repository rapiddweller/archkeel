# AD-2591: Python `fileConfig` is a window at use

Status: accepted. Applies [AD-2260](ad-2260-doors-and-windows-the-one-model.md).

`from logging.config import fileConfig` binds a written name. The import is a door.
A call can read a configuration that names code to load. The survey reports the call as a window.
A read that can hand the function to unseen code also keeps its window.

The survey carries the binding through aliases and project re-exports. If the origin is unknown
and the call names `fileConfig`, the survey records a gap at the call. The re-export table tracks
possible origins; it does not prove which function runs. This decision covers this function only.

Keeping the window on the written import reports a site that does not read a configuration.
Removing the import site alone can hide a call through a re-export.
`hazards_importers_tests.rs` checks the plain import, an alias, a re-export, and an unresolved call.
The `fileConfig` plant in `python_stdlib_importer_plants.py` executes the imported alias on CPython.
