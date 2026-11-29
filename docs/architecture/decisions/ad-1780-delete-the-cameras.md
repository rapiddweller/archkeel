# AD-1780: Delete the cameras

**Status.** Accepted.

**Decision.** Keep written imports and runtime window sites. Remove exemptions that treat runtime
behavior as harmless without a checked premise.

- PY_IMPORTLIB: retain reads of `importlib.metadata` and `importlib.abc` as windows.
  Keep written imports and fixed-name loader identity.
- ArchKeel imports its version from a build-generated module instead of reading metadata at runtime.
- PY_INERT: retain runtime read sites instead of inferring that their values have no effects.

**Reason.** A runtime value can differ from its written import. A metadata read can invoke a
custom distribution finder. A name or annotation does not establish the runtime value.

**Rejected.** Keep a list of metadata names that appear harmless. That list cannot bound runtime
effects.

**Limit.** Other camera families remain until their separate changes. A window is not a violation.

**Checked by.** Python collector hazard tests and `tests/test_cli_native_python_imports.py`.
