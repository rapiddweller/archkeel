# AD-3940: A written type name is no `Any` when the project proves its binding

The survey of `any_annotation` held each module that wrote a type name it could not read
(#2648). On DATAMIMIC CE 85f40187, 188 modules carried this hold. It kept
`NO-OPAQUE-ANNOTATIONS` at `no_receipt`.

1. A module-level name is proven when it has one binding and the binding holds no `Any`.
   These bindings count: a class, an alias (`X = ...`, `X: TypeAlias = ...`, `type X = ...`)
   whose value holds no `Any` and only proven names, and a `TypeVar`, `ParamSpec`,
   `TypeVarTuple` or `NewType`.
2. The proof covers all modules and repeats until no name is added, at most eight rounds. An
   alias may use a name of another module. An alias may name itself.
3. A class decorator keeps the proof only when it is on a short list that returns the class:
   `dataclasses.dataclass`, `pydantic.dataclasses.dataclass`, `typing.final`,
   `typing.runtime_checkable`, `functools.total_ordering`, `enum.unique`.
4. A name of the standard library is proven, except the modules `typing`, `typing_extensions`
   and `_typeshed`. A project module that shadows a standard module is not proven.
5. A short list names the objects of `pydantic`, `pydantic_core` and `lxml.etree` that are classes
   or aliases without `Any` (for example `StrictStr`, `BaseModel`, `etree._Element`). It
   holds the names that the CE uses most. No other third-party name is read, because the
   survey does not read the package: `pydantic.json_schema.JsonSchemaValue` holds `Any`.
6. A form that the survey cannot read keeps the hold: a name of another third-party package, a name
   under `if TYPE_CHECKING`, a re-export of an outside name, a second binding, an unlisted
   decorator, and an alias that holds `Any`.

We reject a rule that trusts every imported name. A third-party module can export an alias of
`Any`, and the survey does not read it.

Known limit: a plain alias `X = Any` records no site of its own. A use of `X` keeps the hold.
