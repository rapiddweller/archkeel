# AD-3950: A bare class name is no `Any` when the project proves the class

The survey of `any_annotation` held each module that wrote a type name it could not read
(#2648). On DATAMIMIC CE 85f40187, 188 modules carried this hold. It kept
`NO-OPAQUE-ANNOTATIONS` at `no_receipt`.

1. A class of the project is proven when it has no decorator, no type parameter list, no class
   keyword and no metaclass, and each base is a plain name. A base is a builtin class, a proven
   class, or a name of the table in point 3. The proof covers all modules and repeats until no
   class is added, at most eight rounds. A cycle of bases is never proven.
2. The proof reads a bare class name only. An alias, a `TypeVar`, a `NewType`, a decorator, a
   subscript and an operator are read as before this decision: they keep their hold.
3. One table (`constructs_read_names.rs`) names the classes of other packages that the survey
   reads without reading the package. Each row is a claim that ArchKeel does not check. We read
   the definition in the installed package; no other version was read. A new version can break
   a row.

   | Name | Why it is no `Any` | Read in |
   |---|---|---|
   | `pydantic.BaseModel` | A class. | pydantic 2.10.5 |
   | `lxml.etree._Element` | A class. | lxml 5.3.1 |
   | 40 names of the standard library (`decimal.Decimal`, `os.PathLike`, `subprocess.Popen`, ...) | A class: `inspect.isclass` is true. | Python 3.10 to 3.13 |

   A name that is not in the table keeps the hold, also a name of the standard library:
   `wsgiref.types.WSGIEnvironment` is `dict[str, Any]`.
4. A package that a source root supplies, also as a namespace package without `__init__.py`,
   supplies its names. They are not read.

## Removed forms

The first version of this decision read more. Review of #2694 found nine counter-examples that
read `Any` as no `Any`. We removed the forms instead of closing each case:

1. A blanket rule for the standard library: `WSGIEnvironment` is `dict[str, Any]`.
2. A decorator trusted by its spelling (`pydantic.dataclasses.dataclass`): a source root can
   supply the package.
3. `NewType('Value', list[Any])`: the type argument was not read.
4. `TypeVar('Value', bound=list[Any])`: the bound, a constraint and a default were not read.
5. `Container[int]` as an alias: `Container.__class_getitem__` can return `Any`.
6. `Container | int` as an alias: a metaclass `__or__` can return `Any`.
7. `Union[Container] | int` as an alias: it collapses to the project class.
8. `@final(replace)`: a called decorator returns an arbitrary object.
9. A decorator of a package that a source root supplies (point 4).

We reject a closed grammar for alias values. Each added form needed a proof about code of the
project that the survey does not read. A later decision can add an alias form with its own
counter-examples.
