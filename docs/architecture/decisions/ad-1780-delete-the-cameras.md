# AD-1780: Delete the cameras

**Status.** Accepted.

**Decision.** Keep written imports and runtime window sites. Remove exemptions that treat runtime
behavior as harmless without a checked premise.

- PY_IMPORTLIB: retain reads of `importlib.metadata` and `importlib.abc` as windows.
  Keep written imports and fixed-name loader identity.
- ArchKeel imports its version from a build-generated module instead of reading metadata at runtime.
- PY_INERT: retain runtime read sites instead of inferring that their values have no effects.
- PY_PATH: a directory listing cannot close a runtime `sys.path` write.
- PY_COPY: a copied local can be a module returned by runtime code. Keep the attribute write as a
  window and cite the write in the affected import gap.
- PY_LAZY: literal lazy-table targets are door evidence; kept. Remove lazy publication proofs
  (AD-654 and AD-1700) and the window exemptions of AD-560. Non-literal targets stay open.
- PY_ESCAPE: a receiver attribute write opens the class inventory. Keep written violations
  when their evidence still holds (AD-1760).
- PY_ESCAPE / `call_owner`: the lead narrowed the decision after review. The receiver class
  inventory must be closed at the call. A sole escape in the same straight-line flow can
  follow the call. Other escapes and cross-module class writes keep the call UNKNOWN.
- PY_ESCAPE / `boundary_types`: an initializer that writes to its receiver leaves the class
  inventory open. Its signature alone cannot establish a PASS.
- TS_BROWSER: keep receiver windows; a written read and a sole written global publication can keep a FAIL when other receivers are provably fresh.
- TS_GENERATED: read the shipped script. A generation footer does not prove that the output matches its sources.
- TS_FACTORY: keep the written call to the factory. Report branch effects and returned members as a window at the call.
- TS_UMD: keep the written publication. Report branch and factory effects there; the envelope cannot prove standard globals.
- TS_GLOBAL: keep written imports, declarations and lexically proved global names. Report a runtime window when a writer can change the value (AD-2160).

| Case | Decision | Evidence |
|---|---|---|
| `unittest.main()` | Window | Command-line names can select test modules. |
| `unittest.main(verbosity=2)` | Window | The other arguments do not bound command-line names. |
| `xml.sax.make_parser()` | Window | The parser selection can come from the environment. |
| Local annotation followed by `isinstance` | Window | The call reads `types.CodeType` at runtime. |
| `__spec__` read | Window | The module can expose a custom specification. |
| `globals()` key view | Window | A runtime namespace can change. |
| `sys.modules` membership | Window | The import state can change at runtime. |
| `types.CodeType` in `isinstance` | Window | The call reads the runtime attribute. |
| `CodeType` local annotation | Door | Python does not evaluate a local variable annotation. Its written import keeps its separate gap. |
| Function `__globals__` read | Window | A runtime namespace can expose code regardless of the lookup form. |
| Class `code` and `sys.path` reads | Window | A descriptor or mutable import state can affect the runtime value. |
| `sys.path.append` of a clean directory | Window | A camera-backed FAIL becomes an honest window: the listing does not prove the runtime `typing.Any` identity. |
| Unimported directory entries | Window | Their scan-time names do not close the runtime path write. |
| `typing.Any` without a path write | Door | The written import and unchanged import environment prove the identity used by the FAIL. |
| `setattr` or `delattr` on a copied local | Window | Runtime copy hooks can return a scanned module. The gap cites the write. |
| A lazy table's literal import target | Door | The source names the target. Both `NO-LIB` regressions keep their FAIL. |
| A lazy export or a computed loader call | Window | The named targets do not prove which value the function publishes or how it uses the namespace. |
| An attribute write on a method receiver | Window | A descriptor or class hook can change the class. The receiver name does not prove an instance-only effect. |
| `Store().page()` with a closed receiver inventory at the call | Door | The first escape cannot run before this call. A later invocation or a PASS needs its own evidence. |
| `Store` escapes before the call or with unknown timing | Window | Code that receives the class can replace `Store.__new__` or `Store.page`. A cross-module write also leaves this window open. |
| A constructor or lookup hook, inherited or explicit, or an unproved receiver class | Window | An initializer, hook, metaclass, decorator or rebound name can change what the member name refers to. |

**Reason.** A runtime value can differ from its written import. A metadata read can invoke a
custom distribution finder. A name or annotation does not establish the runtime value.

**Rejected.** Keep a list of metadata names that appear harmless. That list cannot bound runtime
effects.

**Limit.** Other camera families remain until their separate changes. A window is not a violation.

**Checked by.** Python collector hazard tests and `tests/test_cli_native_python_imports.py`.
