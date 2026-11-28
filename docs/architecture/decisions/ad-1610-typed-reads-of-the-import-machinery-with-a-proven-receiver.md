# AD-1610: Typed reads of the import machinery with a proven receiver

Status: accepted. Issues #2231 and #2087 (DATAMIMIC CE, release blocker). Refines AD-574 for the
statement gap, and AD-1211 for the closed grammar. The hold of an outside file stays AD-1211.

## Why

On the CE copy (e1000a6e), `importlib` reads made 6 `dynamic_import` gaps and one outside script held
the symbol records of 540 modules. None of them loads a module by a computed name or writes a binding:
`importlib.metadata.version(x)`, `Traversable` as a type, `importlib.resources.files("pkg")`,
`importlib.util.find_spec("name")`. The gaps hold 38 rules and 644 `interface.usage_unknown` gaps.

## Decision

**In the scan** (`hazards_reads.rs`, `hazards_taken.rs`). A call is a typed read when its callee is
proven the standard function (each binding of its root name gives one origin, the name is bound once or
`importlib` has plain bindings only, the module has no star import) and its argument is one text written in
the source with no keyword:

1. `importlib.util.find_spec("name")`, undotted: no site. A dotted name imports the package above it;
   a computed name is any module; both keep the gap.
2. `importlib.resources.files("a.b")`: the literal import edge of AD-472 (`a.b` and the packages above
   it), no gap. A rule can forbid the edge. A computed name keeps the gap.
3. `importlib.metadata.version(...)` and `PackageNotFoundError` were inert already (AD-472); the read
   `importlib.metadata.version` also holds for a module that imports `importlib.metadata` next to
   `importlib.util`. `Traversable` (`importlib.abc`, `importlib.resources.abc`) is a class that only
   types a resource: inert in each position.
4. **The import statement.** `import importlib.sub`, `from importlib.resources import files`,
   `from importlib.util import find_spec` and `from importlib import metadata` (or an alias) keep
   their statement gap (AD-574) unless a typed read is all that the name does: no other site names it,
   and no other module of the scan takes the binding. `hazards::taken` answers that by what resolves:
   an import record of the name, a star import, an attribute chain whose import origin reaches the
   name, a use of the module (or a package above it) as a value, a text of a read by name (`getattr`).
   The earlier test of AD-1058 (`exposed`) counts each attribute of the same name anywhere, which makes
   `files` and `metadata` exposed in any large scan, so it is not used here. A computed read of the
   module is a site of the module that makes it.

   **Why the statement is not simply dropped.** The reexport table of AD-1094 tracks a module that holds
   a hazard name, not a hazard itself; for `importlib` the statement is the only site. A first version
   that dropped the statement of `import importlib.util` made `from app.a import importlib` followed by
   `importlib.util.find_spec(n)` pass (measured on main with a bare `import importlib`: the same hole
   exists there, and this change does not widen it: the statement stays when a module takes the name).

**Outside the scan** (`outside_grammar.rs`). An outside file holds nothing only inside the closed grammar
(AD-1211). The typed reads do not apply to the sites of an outside file (`Proof.outside`): a file that is
not closed keeps every site, and a `version("app")` next to an `open(..., "w")` still holds. The
grammar gets, for a file that is closed otherwise:

1. A plain `import importlib.metadata`, `import importlib.resources` or `import importlib.util`.
2. `importlib.metadata.version("text")`, `importlib.util.find_spec("name") is None` (or `is not None`)
   with an undotted name, and `importlib.resources.files("a.b").joinpath("text")...` ending in
   `read_text`, `read_bytes`, `is_file` or `is_dir` with texts only: each value is a text, bytes or
   a bool. `open`, `write_text`, `unlink`, a kept path, a computed name and `from importlib import ...`
   are not in the grammar. `importlib` is a reserved name.
3. **The shadow rule** (class rule of AD-1211). The script directory is first on `sys.path`: a `csv.py`
   beside the script runs when `importlib.metadata` imports `csv`. These imports are in the grammar only
   when no entry beside the script or in the repository root (the file itself included; the name before
   the first dot of a `.py`, `.pyc`, `.so` or a directory) is a standard library module of the request
   or the first part of a text of the file.

The imported package object (`files(pkg)` with `import pkg`) is not in the grammar: it hands a module
object to a function, and no CE script needs it. Iterating `sys.modules` is not in the grammar either.

## Measured

CE ZERO frame of lane F (CE `development` with `CE-ZERO.patch` and the declarations; core of main
against this change; `designs/lane-f/2088-measure-zero-frame.md`):

| | main | this change |
|---|---|---|
| `dynamic_import` gaps | 66 | 55 |
| `importlib` sites | `importlib.metadata` in `app`, `build`, `determinism`, `project_runner`, `use_cases`; `importlib.resources.files` and `Traversable` in `resources.api`; `importlib.util` in `mcp.cli` | `importlib.util` in `mcp.cli` (a computed `find_spec(name)`: correct) |
| rules PASS / UNKNOWN | 255 / 21 | 255 / 21 |
| `RESOURCES-API-TYPES` first cause | `demo_names`: no record (a hazard module) | `demo_names:return`: `external_type collections.abc.Iterator`, the open sites of the standard library premise (#2239) |
| `AUTHORING-API-TYPES` first cause | `AuthoringApplication`: no record for the entry (a hazard module) | `AuthoringApplication`: `member_no_record`, a class with an imported base (class rules, #2088) |

The two rules do not flip yet: the hazard cause is gone, and the next cause of each is another work item.
The survey drops the statement before it decides which modules are hazard modules (symbol records exist
again for `resources.api` and `application.app`). On CE `e1000a6e` without the patch the outside script
still holds 10 gaps; with the script of lane A (no `importlib`) they are 0 on both cores.

## Can it enable a PASS? Yes

The counter-examples are in `tests/test_cli_python_typed_reads.py` (run with Python where they write)
and in the unit tests of `hazards_reads_tests.rs` and `outside_grammar.rs`: the write chain of the same
resource, a kept path, `open`, a typed read next to a plain write (the file is not closed, so it keeps
its sites), a computed name, a dotted `find_spec`, `importlib` rebound, a star import, a parameter or a
class named `importlib`, a spec that loads (`exec_module`), a shadow `csv.py` beside the script or at
the root, a package named like a text, and eight forms in which another module takes the binding
(from-import, alias, attribute, module as value, `getattr`, star import). Mutations: the shadow check
off fails a unit test; `write_text` in the read list fails one.

## Limit

The statement `from importlib import metadata` of two CE modules stays a gap: a text such as
`"x.metadata"` in another module counts as taking the name. A bare `import importlib` that another
module re-exports (`from app.a import importlib` then `importlib.util.find_spec(n)`) passes on main
and still passes: a separate hole, not changed here.
