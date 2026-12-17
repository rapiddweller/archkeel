# AD-3986: Verify standard Python annotation forms

## Decision

For #2648, extend AD-3954 in the Python collector. `declared/standard.rs::VERIFIED`
replaces `PLAIN_BASES`. It records the first verified minor and the dependencies
of each operation. Stop after 3.13. The collector does not accept a 3.10 request.
Require complete inputs, standard resolution, known roots and stable bindings.
Use `Names` and the existing class proof. Eval still decides the verdict.

A stable binding can still refer to a changed object. `ClassWrites` records
the receiver of a store or deletion, including calls through writer aliases.
Follow possible receiver aliases across the scan. A write to any attribute
of a listed object invalidates all dependent entries. A matching name can
withhold evidence for an unrelated object. It never grants evidence.

A leaf supports a reference or a union. It does not prove subscription.
An enum lookup reads a member. Even `Union[E]` can return `E` itself.
Check every type in a collection, callable signature or union. Accept only
literal metadata in exported `Annotated` aliases. Require a single string
argument for `TypeVar`. A package requirement does not prove the installed
`typing_extensions` implementation. Keep that hold.

For #2714, use the same single-string proof for `ParamSpec` and `TypeVarTuple`.
Require a string and a visible builtin type for `NewType`. Reject keywords and unproven bases.
Check the operands of `Union`, `Optional`, `Unpack` and the parameter form of `Callable`.
These checks use the same import, binding order and library integrity evidence as `TypeVar`.

For the review of #2838, keep the role of each proven value through imports and assignments.
Use one key check for direct applications and previous assignments. `Union` needs at least one argument.
`Optional` and `Unpack` need one type, not a tuple with one item.
`Callable` needs a list of types, an ellipsis or a proven `ParamSpec`.
On CPython 3.11–3.13, `collections.abc.Callable[int, int]` raises `TypeError`.
`typing.Callable[int, int]` accepts the same key, but `int` does not prove the parameter role.

A subscript can pass a key to user code. Treating every `Callable[P, int]` as an escape
also invalidates the proof for `P` and its constructor. Keep named keys of module-level
annotated assignments pending while the reader checks the complete expressions.
If any result lacks proof, restore all pending escapes and recompute once with those vetoes.
Other writes and escapes always apply. An unproven operation can withhold proof for another alias.

For #2847, use the same pending check for a direct assignment of an imported value.
Require a resolved, intact standard collection before propagating its subscription role.
Check every parent package of a standard module or dependency.
Code that receives `collections` can replace `collections.abc.Iterable` or `collections.abc.Callable`.
This also withholds the proof for `typing.Callable`, which depends on `collections.abc`.
For example, `X = typing.List` and `X: TypeAlias = typing.List` both allow `X[int]`.
On CPython 3.11–3.13, `X[int, str]` and `X[int][str]` raise `TypeError`.
The fixed `typing` collections require one argument for sequences and two for mappings.
`typing.Tuple` accepts a variable number of arguments.

Require one direct dataclass decorator with literal boolean options.
With no base or keyword, the metaclass is `type`. This matters for slots:
a custom metaclass can return `Any` on the second construction (CPython 3.11).
Reject exposed factories, namespace writes and unverified eager field expressions.
A field can install a subscription hook before the decorator runs. Check the
annotations themselves separately, also when the class header is proven.

## Source evidence

Line numbers follow the CPython 3.10, 3.11, 3.12 and 3.13 branches in order.
AD-3954 gives the union and base evidence for `ABC` and `Protocol`.

- `Lib/dataclasses.py`: the wrapper returns the result at 1184/1232/1275/1354.
  `_add_slots` calls the original metaclass at 1144/1190/1233/1293.
- `Lib/enum.py`: `unique` returns the enumeration at 1024/1588/1624/1672.
  Subscription reads a member at 440/792/813/795. `StrEnum` starts in 3.11.
- `Lib/typing.py`: `TypedDict` constructs a class at 2350/3000/2906/3186.
  `runtime_checkable` returns the class at 1734/2284/2184/2391.
  `Literal`, `Annotated` and `Callable` construct aliases at 564/761/785/847,
  1704/2253/2137/2349 and 1189/1637/1543/1739 respectively.
  `Lib/_collections_abc.py` installs the callable alias at 572/522/555/559.
  `TypeVar` uses `Lib/typing.py` 754/995, then `Objects/typevarobject.c` 326/416.
- `Lib/os.py` 1086/1087/1123/1133 and `Python/context.c` 1193/1201/1192/1193
  provide generic aliases for `PathLike` and `Token`.
- Read only the class for `stat_result` (`Modules/posixmodule.c` 2220/2230/2297/2376),
  `LogRecord` and `Logger` (`Lib/logging/__init__.py` 271/280/286/286 and 1420/1432/1482/1468).
  `Path` uses `Lib/pathlib.py` 945/857/824, then `Lib/pathlib/_local.py` 482.
  `Decimal` uses `Modules/_decimal/_decimal.c` 4842/4963/4913/5099 or
  `Lib/_pydecimal.py` 513/523/426/428.

## Checks

`declared/kind_tests.rs` checks the importer, slots replacement, eager fields,
shadows and writes. `constructs_aliases_tests.rs` covers the operator probes.

An argument can expose a dependency to writes through a parameter.
Use the same receiver aliases for calls and stores. This can withhold
evidence for a read-only call. A name match cannot prove a safe call.
A type variable also needs the union implementation after construction.
The importer tests in `standard_write_tests.rs` check both cases.

Use the resolved import to track the source module of a receiver. Follow
inputs of assignments, including containers and nested expressions. A write
through one of these paths can affect any operation from the same module.
This conservative limit avoids a second list of private implementation
functions. The dataclass check uses the same standard binding proof.

`library_integrity.rs` owns `ClassWrites::intact`. Check each dependency
after resolving its origin. The annotation table and mapping reader use
the same scan, including imports outside the selected package.
Missing coverage or a dunder write on an unknown receiver withholds
library evidence. A plain local class with one binding is a known receiver.

Allow calls, decorators, annotations, bases, builtin instance and subclass
checks, subscriptions and attribute reads. Inspect nested calls separately.
The existing guard reader identifies the boolean `TYPE_CHECKING` test.
Other value uses expose imported objects, even without a later visible
write. Expand these names with the same alias graph as writes. Keep the
library veto separate from project aliases, which have their own proof.
An enum hook can change its members. Do not publish a closed inventory
from an enum with a special method.

## Review of implicit dispatch in #2777

The builtin name alone cannot establish that a type check is safe. The target's
metaclass can receive the first argument of isinstance or issubclass. An arbitrary
subscription can pass its key to user code. The receiver walk tracks local class
values in runtime keys. The library walk also checks imported operands in eager
annotations and bases passed to an explicit metaclass. A visible builtin container
and a string key are controls. The ordinary annotation reader still resolves the
type arguments. This change does not establish that all Python dispatch is known.
