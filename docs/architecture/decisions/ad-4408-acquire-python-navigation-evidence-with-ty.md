# AD-4408: Acquire Python navigation evidence with ty

**Status.** Superseded by the Python row of
[AD-4407](ad-4407-evaluate-resolvers-for-code-navigation.md). The design below is historical.

The platform wheel carries Pyrefly, its licence and its SBOM. The helper uses only staged
source and runs offline. If it is missing or fails, Code and Explorer report partial call coverage and
keep written calls. A navigation link can name an overload or a type-only declaration.
It does not prove which function runs.

## Boundary and inputs

Only the Python collector imports `ty`, isolated in `survey::ty_navigation`. Keep the adapter
private. Use the existing `prepared.navigation` flag independently of verification. Do not run a
Python environment, language server, project command or package installer. The only published result
is the typed `FACTS` reply (`SourceCallCandidate` with `NavigationBinding::Analyzer`).

Pin `astral-sh/ty` release **`1.5.0`** (commit `0942e1bcb2317ba81e6d109671fc8c5b3927ecea`), whose
`ruff` submodule commit is **`650cd513d4cb3f50c2694b68a895e2a5e86854f1`**. Pin
`https://github.com/astral-sh/ruff?rev=650cd513d4cb3f50c2694b68a895e2a5e86854f1` in
`src/engine/Cargo.toml` and `src/engine/Cargo.lock` for `ty_ide`, `ty_project`, `ruff_db`
(`default-features = false`) and `ty_text_size` (alias for `ruff_text_size`). Link into
`archkeel-core`. No executable or SDK accompanies the platform wheels.

Build `InMemorySystem` + `MemoryFileSystem` + `ProjectDatabase` from the collector's decoded files,
fixed virtual root (`/repo`), derived import roots and target Python version (`3.11`–`3.14`). Do
not read host settings, environment packages or files outside the request.

Match call sites to `CallFact` records by exact `(rel, start, end)` byte span (not start byte or
`(rel, line, column)` alone) so chained calls such as `f(x).m()`, `f(x)()` and `(f(x))()` never
collide. Match `ty_ide::goto_definition` target `focus_range()` against exact declaration name
`(rel, name_start, name_end)` byte spans so callable parameters on a `def` signature line never
resolve to the enclosing function.

A link names the declared method. A subclass can override it, also a method of a `Protocol`. The same rule holds
for `self.run()` and `x.run()`: the type at the call decides, not the class that owns the method. So
`def use(self: Other): self.run()` links to `Other.run`. The link stays away if the class of the receiver (from
`ty_ide::goto_type_definition`) or a base of it that the scan resolves:
- writes in its text an attribute with this name, on any object: `self.run = other`, `me.run = other`,
  `setattr(self, "run", f)`, `object.__setattr__(self, "run", f)`, `self.__dict__["run"] = f`, `vars(self)["run"] = f`;
- defines `__getattribute__`, or defines or writes `__class__`.

`ClassWrites` already records these names. The rule also refuses some correct links, because it reads neither the
object nor the order of statements. Another string with this name, such as a dictionary key, does not count. Accepted limit: in pytest, `_NodeReporter.finalize` calls `self.to_xml()` and replaces it later.
If `ty` gives several methods for `self` or `cls`, as after `isinstance(self, Sub)`, no method is linked.
`Box().run()` stays open if `Box` or a base writes `__new__`, because the call can give another type.

Limits (#2933): these replacements are not seen, so the link can name a method that does not run:
- a write with a computed name (`setattr(self, name, value)`), or a write outside the class;
- a write through a method or an alias of the namespace (`self.__dict__.update(run=f)`, `d = self.__dict__; d["run"] = f`);
- a write of the whole namespace (`self.__dict__ = {...}`, `self.__dict__ |= {...}`);
- a write through another name of the function (`s = setattr; s(self, "run", f)`);
- a decorator of the calling method that passes another object as `self`;
- a replacement in a base class that the class reaches by a re-export, as `module.Base` or as `Base[int]`;
- an object from `Box()` that a name holds first (`box = Box(); box.run()`), if `Box.__new__` returns another type.
`__getattr__`, `__setattr__` and `__init_subclass__` do not keep a call open.

The same check covers a nested class that a method names through its own object (`self.Inner()`).
It does not cover a nested class that a call names through the class (`Box.Inner()`, `cls.Inner()`,
`type(self).Inner()`) or through another object (`x.Inner()`): these calls link to the written class.
A constructor that the call writes is a target (`super().__init__()`). An unwritten `__init__` is a target only if `ty`
gives nothing else: `self.__class__()`, `self.kind()`. Next to its class, link the class only: `Box()`, `self.Inner()` (#3108).
An unwritten `__new__` is no target, because `__init__` can run too (#2933).

In a branch that `ty` holds for dead, such as the `else` of `if hasattr(self, "x")`, it names no target at the call.
Then one generated in-memory file gives the answer. It imports each class and asks for the member (`lambda: o.run()`);
`o` is an object, `t` the class. It answers only for a `self` or `cls` without annotation that its method uses only for
attributes and in `hasattr`, so that no other check can narrow the type. A class whose name gives another declaration in
this file gets no answer. A private name (`self.__run()`) stays open. The file is below `.git`, where Git tracks nothing.

A decorated function is a target only if `ty_ide::goto_definition` on its sole decorator gives only
declarations of `contextmanager` or `asynccontextmanager` in the `contextlib` file that `ty` contains
(AD-520, #3108). Compare the file and the declared name, never the written decorator name. A decorator
with another possible declaration, or a root name that a function declares `global`, leaves the call
open. A decorated method keeps the receiver check.

**Recursive type aliases (#3131).** `ty` 1.5.0 does not return for a type alias that names itself in strings over other aliases:
`O = Dict[str, "J"]`, `A = List["J"]`, `J = Union[O, A]`. One such alias stopped the whole Python index.
`ty_navigation::aliases` replaces these strings with blanks, only in the copy that `ty` reads. A string is blank if it
closes a cycle of aliases, and another alias of the same cycle holds such a string too. If one alias holds all strings, `ty` returns.
The module reads all bindings of a name together, without scopes, because each of them can close the cycle.
A string below `Literal` is a value and stays, also for `t.Literal` and for an import with `as`: without it, an overloaded call links wrongly.
A string argument of a call stays for the same reason. `NewType`, `TypeVar` and `cast` do not hang `ty` in such a cycle.
Each blank string gives an entry in `source_call_limitations` with file and line, and the source calls count as partial.
`call_paths` shows both. Verdicts do not read them.
Accepted: dictionary reads can have the same form (`key = node["parent"]`, `parent = tree[key]["key"]`) and then state a limit without need.
The two reads can be in different functions, because the module reads all bindings of a name together.
Measured: none in httpx, requests, scrapy, pytest and sqlalchemy, two in `src/archkeel`.
If `d` is a `TypedDict`, `url = d["host"]` and `host = d["url"]` lose the type, so `url.go()` and `host.go()` have no link. If the object is
of a class with an overloaded `__getitem__` and `Literal` keys, the blank key selects another overload, so the link is wrong:

```python
class Config:
    @overload
    def __getitem__(self, key: Literal["host"]) -> Host: ...
    @overload
    def __getitem__(self, key: str) -> Other: ...
def use(config: Config):
    url = config["host"]
    host = config["url"]
    url.go()              # links to Other.go, runs Host.go
```

The answer states both places as limits. No class of the six projects has such a method. The other choice is a list of all
typing forms; each form that it misses is a scan that never ends.

Remove this module in one step when a pinned `ty` returns for this form. A time limit is no solution: `ty` does not
stop between its steps, and a slow project can reach the limit without an error.
Limit: the module reads one file. If the cycle goes over two modules, `ty` still does not return. Workarounds: annotate
all aliases of the cycle with `TypeAlias`, or keep them in one module, or leave one of the files out of `[scan] roots`.
`scan.exclude` in the contract does not help, because the code index also reads excluded files.
Limit: `NamedTuple(...)` or `TypedDict(...)` written inside a subscript of the cycle (`O = List[TypedDict("P", {"a": "J"})]`) can still hang `ty`.
The same types as a class or as an own assignment do not hang.

## Evidence and authority

Preserve all existing call, reference, import, symbol and lexical navigation facts. `ty_navigation`
appends `NavigationBinding::Analyzer { producer: "ty 650cd513d4cb3f50c2694b68a895e2a5e86854f1" }`
candidates. No second resolver links Python calls. A `self` call has the same binding.
The kind `Receiver` stays in FACTS for other languages. Python does not write it, and `claims::check` refuses it. The check accepts that
producer witness with `NavigationTrust::Linked`. If the written target of the call is a class, function or
method, the link must name the same one. If it is a re-export, the link must name the end of the route that
FACTS prove (`reexport_chain`). Without a proven route, and for a field or an alias, `ty` states the
definition (#3047). A refusal names the file, line, call and target. `archkeel-admission` validates structure and resets
trust to `Unverified` on wire decode. `Model` and `Eval` never read `source_call_candidates`.

## Dependency policy, SBOM and AD-1097 refinement

1. **Contract (`.archkeel.json`):** `EXTERNAL-RUFF-DB`, `EXTERNAL-TY-IDE` and `EXTERNAL-TY-PROJECT`
   (`decided_by: "architect"`) restrict those three crates to
   `native.archkeel_python_collector.survey.ty_navigation`. The Cargo alias `ty_text_size` resolves
   to package `ruff_text_size`, so the existing `EXTERNAL-RUFF-TEXT-SIZE` rule covers both versions
   (`0.0.21` and the pinned git version `0.0.24`).
2. **Dependency policy (`src/engine/deny.toml`):** `allow-git = ["https://github.com/astral-sh/ruff"]`,
   `mio` allowed only via `wrappers = ["notify"]` (pulled without its `net` feature), the 10
   smallest transitive license exceptions, 17 pinned duplicate-version skips (`0.0.21` vs `0.0.24`
   Ruff crates, `salsa` `0.28.7` vs `0.29.0`, `toml`/`winnow`/`char_str`/`get-size*`), and
   `ruff_python_{parser,ast,trivia}` wrapper lists expanded for `ty` internals.
3. **CycloneDX SBOM (`src/engine/hatch_build.py`):** Git crates have no `Cargo.lock` SHA-256
   checksum. Emit the git commit SHA in component `bom-ref`/`purl` (`vcs_url`), `version`
   (`+<git>.<sha>`), `hashes` (`SHA-1`) and `externalReferences` (`vcs`).
4. **AD-1097 remote-pinned-git refinement (`src/engine/collection/runner/src/outside_reach.rs`):**
   In the resolved `cargo metadata` graph (`by_graph`), a package pinned to a remote
   `git+https://...#<40-hex>` commit whose canonical manifest directory is strictly outside
   `workspace_root` and every scanned member directory, and whose package name matches no workspace
   member (`!git_copy`), is treated as registry-equivalent immutable external source (`local = false`),
   even when it contains a `proc-macro`, `custom-build` or feature `cfg`. `walk()` still traverses its
   dependency graph so any downstream `path`, `git+file://`, unpinned `git+` or member-named edge
   still holds the member. Unresolved fallback (`by_direct_facts`) keeps all `git+` dependencies as
   outside edges because the transitive graph is unknown.
5. **Windows deferral (`#2911`):** Because `astral-sh/ruff` snapshot paths exceed Windows `MAX_PATH`,
   Windows wheels and `windows-native` / `windows-cache` CI jobs are removed until 5.0 is stable.
