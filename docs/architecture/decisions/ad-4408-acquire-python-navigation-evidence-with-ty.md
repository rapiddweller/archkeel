# AD-4408: Acquire Python navigation evidence with ty

**Status.** Accepted. Implements the Python decision in
[AD-4407](ad-4407-evaluate-resolvers-for-code-navigation.md). Category A: Explorer needs the
declaration behind a written use. No binding rule requests a stronger proof.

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

A link names the written declaration. The same rule holds for `self.run()` and `x.run()`. Keep the
call open only if the receiver class (from `ty_ide::goto_type_definition`) or a base of it:
- writes exactly this name on its own object or class (`self.run = other`, `setattr(self, "run", other)`);
- defines `__getattribute__`, or defines or writes `__class__`.

A replacement anywhere in the class counts, also after the call. The order of statements is not read.
Accepted limit: in pytest, `_NodeReporter.finalize` calls `self.to_xml()` and replaces it later. This correct link is lost.
A write with a computed name does not close the link. `__new__`, `__getattr__`, `__setattr__` and
`__init_subclass__` do not close it either (#2933).
The same check covers a nested class that a method names through its own object (`self.Inner()`).
It does not cover a nested class that a call names through the class (`Box.Inner()`, `cls.Inner()`,
`type(self).Inner()`) or through another object (`x.Inner()`): these calls link to the written class.
A constructor that the call writes is a target (`super().__init__()`). An unwritten `__init__` is a target only if `ty`
gives nothing else: `self.__class__()`, `self.kind()`. Next to its class, link the class only: `Box()`, `self.Inner()` (#3108).
An unwritten `__new__` is no target, because `__init__` can run too (#2933).

For `self.run()` and `cls.run()`, the target comes from one generated in-memory file, not from the call. At the call,
`ty` names no target in a branch that it holds for dead, such as the `else` of `if hasattr(self, "x")`. The file imports each
class and asks once for each member that its methods call (`lambda: o.run()`). `o` is an object, `t` the class.
A class whose name gives another declaration in this file gets no answer. A private name (`self.__run()`) stays open.
Classes in a function or below an `if` have no call record, so they get no question.

A decorated function is a target only if `ty_ide::goto_definition` on its sole decorator gives only
declarations of `contextmanager` or `asynccontextmanager` in the `contextlib` file that `ty` contains
(AD-520, #3108). Compare the file and the declared name, never the written decorator name. A decorator
with another possible declaration, or a root name that a function declares `global`, leaves the call
open. A decorated method keeps the receiver check.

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
