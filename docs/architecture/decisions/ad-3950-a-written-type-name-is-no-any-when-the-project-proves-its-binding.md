# AD-3950: A written type name is no `Any` when the project proves its binding

The survey of `any_annotation` held each module that wrote a type name it could not read
(#2648). On DATAMIMIC CE 85f40187, 188 modules carried this hold. It kept
`NO-OPAQUE-ANNOTATIONS` at `no_receipt`.

1. A module-level name is proven when it has one binding and the binding holds no `Any`.
   These bindings count: a class, an alias (`X = ...`, `X: TypeAlias = ...`, `type X = ...`)
   whose value holds no `Any` and only proven names, and a bare `TypeVar("T")`, `ParamSpec("P")`
   or `TypeVarTuple("Ts")`: one string, no bound, constraint or default. `NewType` is not read.
   A subscript is read only when the subscripted name is a builtin container or a name of the
   table in point 5 or of `typing` or `collections.abc`: a class of the project can return `Any`
   from `__class_getitem__`. In the value of an alias, an operand of `|` is read only when it is `None`, a subscript or
   another `|`, or a builtin or library name: a metaclass of the project can return `Any` from
   `__or__`. A class of the project is read only when it stands bare.
2. The proof covers all modules and repeats until no name is added, at most eight rounds. An
   alias may use a name of another module. An alias may name itself.
3. A class decorator keeps the proof only when it is on a short list that returns the class and
   its package is not supplied by a source root:
   `dataclasses.dataclass`, `pydantic.dataclasses.dataclass`, `typing.final`,
   `typing.runtime_checkable`, `functools.total_ordering`, `enum.unique`.
4. A standard library name is not proven by its module. `wsgiref.types.WSGIEnvironment` is
   `dict[str, Any]`. Only the names in the table of point 5 are read. A package that a source
   root supplies, also as a namespace package without `__init__.py`, supplies its names: they
   are not read, and its decorators are not trusted.
5. One table (`constructs_read_names.rs`) names the objects of other packages that the survey
   reads without reading the package. Each row is a claim that ArchKeel does not check. We read the
   definition in the installed package; no other version was read. A new version can break a row.

   | Name | Why it is no `Any` | Read in |
   |---|---|---|
   | `pydantic.BaseModel` | A class. | pydantic 2.10.5 |
   | `pydantic.StrictStr`, `StrictInt`, `StrictFloat`, `StrictBool`, `StrictBytes` | `Annotated[<builtin>, Strict()]` | pydantic 2.10.5 |
   | `pydantic.JsonValue` | A union of `str`, `bool`, `int`, `float`, `None` and itself. | pydantic 2.10.5 |
   | `lxml.etree._Element` | A class. | lxml 5.3.1 |
   | 40 names of the standard library (`decimal.Decimal`, `os.PathLike`, `subprocess.Popen`, ...) | A class: `inspect.isclass` is true. | Python 3.10 to 3.13 |

   Every other name of these packages keeps the hold, for example `pydantic.json_schema.JsonSchemaValue`
   (it holds `Any`), `pydantic.ConfigDict` and `lxml.etree.XMLSyntaxError`. We dropped the names that we did not read.
6. A form that the survey cannot read keeps the hold: a name of another third-party package, a name
   under `if TYPE_CHECKING`, a re-export of an outside name, a second binding, an unlisted
   decorator, and an alias that holds `Any`.

We reject a rule that trusts every imported name. A third-party module can export an alias of
`Any`, and the survey does not read it.

Known limit: a plain alias `X = Any` records no site of its own. A use of `X` keeps the hold.
