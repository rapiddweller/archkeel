# ArchKeel 5.0.0 (unreleased) — Breaking changes and migration

The Rust core decides each run ([AD-432](docs/architecture/decisions/ad-432-the-rust-core-is-the-only-decision-path.md)).
The Python engine of 4.0.1 is deleted. The facts below are measured on the development line and on release 4.0.1.
For an EE or CE gate, follow [docs/migration-4-to-5.md](docs/migration-4-to-5.md).

## Breaking changes

| What | 4.0.1 | 5.0 |
|---|---|---|
| Exit code | `validate`: PASS 0, FAIL 2. With `--baseline`: known violation 0, new violation 1. `report` exits 0 when it observed the repository, also with violations. | `validate` and `report`: PASS 0, FAIL 1, UNKNOWN 3, refusal 2. UNKNOWN never exits 0. |
| `validate` without `archkeel.toml` | Exit 2 with the diagnostic `contract.invalid` ("run archkeel init"). Writes nothing. | Refuses without a verdict (`collection_refused`, exit 2). Run `archkeel init` to draft files; `--no-init` is accepted for compatibility. |
| Child contract location | No child `.archkeel.json` nodes. | A child contract can own only its folder or paths below it. An outside path causes exit 2. |
| Java and Kotlin without `archkeel.toml` | Not detected. | A Maven or Gradle project opens without `archkeel.toml` (#3038). A Standalone scan reads the `java` or `kotlin` directories of the production source sets of each module. Every source set that is no test set counts as production, for example `main`, `<target>Main`, `testFixtures`, `jmh` or `integration`. It lists each test source outside its roots in `excluded_sources`, also in a module without a production set. A file of a test set, `src/test` or `src/<target>Test`, keeps the module name of its package there, so a rule only on test code names `excluded_sources`. Discovery reads the test sets too, and `code_search scope=tests` finds their definitions. Multi-release directories (`src/<set>/java<N>`) are not read and are listed in `excluded_sources`. The namespace is the package directory that every production source shares, so module names stay package names. Without one, the source set folders are the roots with an empty namespace (AD-4469). The production sets decide the language: a language with files only in test sets does not make the layout ambiguous, and its files are listed in `excluded_sources`. Discovery admits one scope for each language. Standalone refuses when a tracked Java or Kotlin file lies outside the detected roots, in no source set, and is no test source and no multi-release source. Both languages compile in one build, so this holds for a file of the other JVM language too. The refusal names the first five files and the count. Limits: production Java and Kotlin sources together refuse as an ambiguous project layout; declare `scan` in `.archkeel.json` or write `archkeel.toml`. With a declared scan, a production file outside the declared roots is not read and not listed, as before. In Discovery, every definition below a `test` or `tests` directory is test code, also in a project that lies below such a directory. Without `archkeel.toml` such a project has no production source, so the start finds no project. |
| Command `check` | Available. | Removed: `invalid_input`, exit 2. Use `archkeel validate --json`. |
| `validate` options | `--against`, `--amendment`, `--write-amendment`, `--accept-new`, `--write-graph`, `--compact-open-decisions`, `--decided-by`, `--rationale` | Removed (`invalid_input`, exit 2). |
| `report` options | `--only`, `--rule`, `--component`, `--full`, `--input`, `--baseline` | Removed (`invalid_input`, exit 2). |
| `init` options | `--source`, `--namespace`, `--language`, `--tsconfig`, `--full`, `--force`, `--collector-argv`, `--collector-output-limit-bytes` | Removed (`invalid_input`, exit 2). Run `init`, then edit `archkeel.toml`. |
| `--baseline`, `--write-baseline` | Baseline file comparison and updates. | Retired and removed (`invalid_input`, exit 2). |
| `report` output | Saved `architecture.json`, focused reports. | `--output FILE` writes `json` (default) or `markdown` (`--format markdown`). Interactive views live in `archkeel studio`. |
| `archkeel.toml` | `collector_argv` starts your own collector. | `collector_argv` is refused: the core runs only its own collectors. All other `[scan]` keys stay. New keys: `collector_timeout_seconds`, `bundler`, `exclude_test_sources`, `python`, `import_roots_ambiguous`, `root`. |
| JSON result | Result schema 7.0 and 8.0. | Starts with `command`, `outcome`, `status`, `exit_code`. A run that decides has a core `frame`. A command refusal has `refusal` and no frame. A collection refusal or a failed file write keeps its frame and also has `refusal`. |
| Removed schemas | `architecture-graph`, `architecture-report`, `architecture-comparison`, `source-member-inventory` | Not written. |
| Python API | `archkeel.api`, `archkeel.analyzer`, `archkeel.check`, `archkeel.ir`, `archkeel.host` | Not in the package. Run `archkeel` as a subprocess and read the JSON. |
| Install | One pure wheel with six runtime dependencies. | Five platform wheels: macOS x86_64 and arm64, manylinux x86_64 and aarch64, and musllinux x86_64. One install includes Studio and MCP. Other platforms, except Windows, need a native build. |
| Windows | A pure Python wheel that could be installed on Windows. | No native Windows wheel. Use WSL or stay on 4.0.1. |
| MCP server | `python -m archkeel.explorer_mcp`. Development builds of 5.0: `archkeel-mcp` with the `mcp` extra. | `archkeel mcp` with the same options. The command `archkeel-mcp` and the extra are removed ([AD-4531](docs/architecture/decisions/ad-4531-ship-mcp-in-the-one-package.md)). |
| Commands | `check`, `init`, `report`, `skill`, `validate` | `validate`, `report`, `rules`, `init`, `contract`, `skill`, `mcp` and `studio` (`explore` is an alias). `check`, `guide`, `story` and `view` are unknown commands. |
| Rust main binary | No Rust collector. | A package without a library names its main binary (the bin named like the package, else the bin of `src/main.rs`) with the package module name, `<namespace>.<package>`. A contract that named it `bin_<name>` must rename those modules (AD-1410). |

## Verdict changes

- 5.0 denies a name that starts with `_` as a port ([AD-9](docs/architecture/decisions/ad-09-components-declare-their-interface.md)). A project that passed in 4.0.1 can fail.
- The core says UNKNOWN when its evidence is not complete, and it names the cause in `frame.gaps`. Some rules that read PASS on 4.0.1 now read UNKNOWN. A proven violation stays FAIL.
- A rule kind that the core does not decide is UNKNOWN with the gap `rule_kind_not_ported`. These kinds are `catalog_argument`, `catalog_use`, `forbidden_effect_under_condition`, `source_ownership` and `bounded_numeric_operand`: 4.0.1 has none of them. No rule kind of 4.0.1 is removed.
- Code that the scan does not read can change a verdict. A Python file outside the scan roots that can write a module of the scan holds the rules that read it ([AD-770](docs/architecture/decisions/ad-770-code-of-the-repository-outside-the-scan-that-writes-a-module-of-the-scan-withholds-its-routes.md)). A Rust crate outside the workspace members that can reach a member holds the member ([AD-1097](docs/architecture/decisions/ad-1097-a-crate-that-is-no-workspace-member-is-foreign-code-in-the-rust-scan.md)). Without `ARCHKEEL_ALLOW_BUILD=1` such a crate is not proven and holds.
- The compiler type-reach facts run `cargo check` only with `ARCHKEEL_ALLOW_BUILD=1` ([AD-1130](docs/architecture/decisions/ad-1130-the-operator-allows-the-build-of-a-scanned-repository.md)). The rules of the contract decide whether a scan needs them. The key `rust_type_reach` in `[scan]`, the premise `rust_type_reach` and the spellings `door_reach` and `door` are removed ([AD-3426](docs/architecture/decisions/ad-3426-one-path-for-the-compiler-evidence-of-a-rust-scan.md)).
- Java and Kotlin: a production scan reads no test source, and lists each test file that it leaves out in `excluded_sources` (#3038, AD-4099). A test source lies below a path part `test` or `tests`, or in a Gradle test set `src/<x>Test/java` or `src/<x>Test/kotlin` (for example `src/jvmTest/kotlin`). This holds for every root in `archkeel.toml` or in the `scan` of `.archkeel.json`, also for a root that lies in a test directory. Before, a file below a `test` or `tests` part was left out without a statement, and a file of a Gradle test set was read as production code. So a rule whose only violation lay in a Gradle test set read FAIL and now reads PASS, or UNKNOWN when the rule then selects no production module. A production scan also lists each test source outside its roots, also in a module without a production root. A production directory with a similar name stays production code: `src/main/java/<package>/LoadTest`, `src/latest/java`, `src/contest/java` and `lib/fooTest/java`. Limit: the path is judged from the repository root, so a project below a `test` or `tests` directory has no production source. With a declared root the run refuses with "no .java files in the requested roots", as before. Without `archkeel.toml` the start finds no project.
- Java and Kotlin: a root in `archkeel.toml` or `.archkeel.json` that lies in a test directory, for example `src/jvmTest/java/shop`, is no longer checked (#3038, AD-4099). If you configured such a root on purpose, a violation that exists only in that test code no longer gives FAIL. The rule now reads PASS, and the file is listed in `excluded_sources`. This is the intended result: Verification checks production code only.
- A binding rule that selects only test code, or another left-out source, now reads UNKNOWN. Its reason names `excluded_sources`. As before, such a rule also makes the other rules of the contract UNKNOWN, except `limit` rules. Remove the rule, or set its `effect` to `warn`: a `warn` rule holds only itself.
- A Python, TypeScript, Rust or Dart project without `archkeel.toml` that also holds a Maven or Gradle build file with production Java or Kotlin sources now refuses as an ambiguous project layout (#3038). Before, the Java and Kotlin sources were not detected, so the run checked the other language and gave a verdict. Declare `scan` in `.archkeel.json` or write `archkeel.toml` to select the language. A build file without production Java or Kotlin sources, or with Java or Kotlin only in test sets, does not change the start.
- Rust: with compiler facts, a path from `super` to an item of the parent module, for example `super::helper()` or `&super::Kept`, is now a use of that module (#3121). Before, only `use super::helper` and `crate::outer::helper()` were read. A rule that forbids the parent, or `complete_requires`, can now read FAIL where it read PASS.
- Dart: a scan reads only files of the Git inventory (#3013). Before, a change of an ignored Dart file could leave a stored PASS that a fresh scan contradicts. An ignored file is no longer checked: a run that read FAIL for it can read PASS. An import of an ignored file, for example a generated `*.g.dart`, now gives UNKNOWN. The gap names the file. To include it, track it with `git add -f <file>`, or add an exception to `.gitignore`. A source file in a Git submodule is a gap that names the file.
- Python and Dart: a tracked link in a scan root whose target Git does not list (missing, or ignored) is a gap when its name has no extension or the extension of the language (#3133). Before, Python gave PASS and no gap for a link to an ignored package directory. A link such as `LICENSE` can now give UNKNOWN. A link with another extension, for example `daten.json` or `notes.md`, gives no gap.
- A `limit` rule measures only files of the Git inventory (#3013). A tracked link whose target is inside the repository but not tracked (missing, or ignored by Git) is unreadable, so the rule is UNKNOWN. Before, a link to an ignored file that exists was measured, and the rule could read PASS or FAIL. A missing target and an ignored target now give the same verdict, and a stored verdict stays equal to a fresh scan.
- An external library is its ecosystem and its name (#3055). `complete_external_scope` reads the standard library of the language of each importing module, and an `external_dependency_scope` rule declares and governs only the library of its ecosystem. A Rust crate with the name of a Python standard module (for example `tempfile`) now needs its own rule: a run that read PASS can read FAIL. A rule can name its library with the new optional field `ecosystem`: `cargo`, `pypi`, `npm`, `pub`, `maven` or `{"standard": "<language>"}`. A rule without it, whose name the project uses in two ecosystems, is never PASS; FAIL when one reading has a violation; UNKNOWN when none has. Its reason names each use and the value of `ecosystem` for each.
- A scope rule without `ecosystem` whose name two ecosystems use reads each of them (#3055, owner condition (b)). A Python rule for a name that a Python module uses inside its sources reads FAIL when a Rust crate of the same name is used outside them, as before this change; the text of the FAIL now says that the rule does not name its library and names the uses. `complete_external_scope` reads FAIL for an import that such a rule declares in one reading only. Way out: set `ecosystem`, for example `"pypi"`.
- A scope rule whose name only another ecosystem uses now reads UNKNOWN, not FAIL (#3055). Example: a Python rule for `toml` whose sources are Python modules, and only a Rust crate imports `toml` outside them: before this change the rule read FAIL, because the core compared names only. The rule means the PyPI library, and the project has no PyPI import of it. Way out: to govern the Rust crate, write a rule with `ecosystem: "cargo"`; to state that the PyPI library is not used, keep the rule and accept the UNKNOWN, or remove the rule.
- A rule on a name outside the project no longer reads PASS when an observed import can reach that name without naming it (#3088, #3090, #3085). It applies to `external_dependency_scope`, to `forbidden_dependency` with `target_kind: "import_namespace"`, and to a `module` target that no scanned module matches. Rules that read PASS can change:
  - `from os import path` now gives FAIL for a rule on `os.path`.
  - `import os`, `from os import *`, a use of the crate `std` and an import of the npm package `lib` give UNKNOWN for a rule on `os.path`, `std.process` and `lib/deep`. The reason says that the import ends above the target.
  - `import os.path` also binds `os`, so it gives UNKNOWN for a rule on `os.system`. `import os.path as q` does not.
  - `process.getBuiltinModule("events")` on the global `process` is an import of `events`. The same call on another object, or of the imported function, gives UNKNOWN.
  - A Node built-in is one module in each written form: a rule on `events` gives FAIL for `node:events`, and a rule on `fs` gives FAIL for `fs/promises`. The Explorer and the topology show the name without the prefix `node:`, except for a module that has no other form (`node:test`).
  - An import of an npm package with the name of a built-in module gives UNKNOWN for a rule on the built-in module.
- A proven builtin import is of the standard library of its language (#3055). Example: `import { once } from 'events'` in TypeScript matches a rule with `ecosystem: {"standard": "typescript"}`, never one with `ecosystem: "npm"`.
- With compiler facts, an operation that a macro of another crate writes in Rust code (`assert_eq!`, `write!`) is now a use at the call. A rule that read PASS because the core missed this use can now read FAIL. A macro call that the compiler reader did not read completely gives UNKNOWN (#3053).

## Known limits

Measured on the ArchKeel repository itself, main `2ce60c55`, one Linux host, release core, no other build running. Median of 3 runs per case; the first open from an empty store is the median of 6 runs.

| Limit | Measurement |
|---|---|
| After any source change, the stores are rebuilt completely. One changed comment line in one Python or Rust file collects every part again, for the Base and the Code store. | First answer after the change: 31.3 s (Python file), 30.9 s (Rust file). First open from an empty store: 31.9 s. Unchanged restart: 1.5 s. Reuse of unchanged parts is planned after 5.0. |
| Java and Kotlin (experimental): a file that ArchKeel cannot read or decode stops the collection of its part and of a system run. | See #2967. |
| When the cache is at its budget, a publication can be refused if a store in use shares a lock slot with the store to evict. Start the command again. | See #2974. |
| On macOS, a TypeScript scan of 64 MiB of source can exceed 300 MiB of resident memory (317 MB measured locally). No hosted job checks memory on macOS. | See #2743. |
| `import importlib.util` with `importlib.util.find_spec("x")` stays an import-system site. Approve a window or write `from importlib.util import find_spec`. | AD-2231 |
| `find_spec(name)` over a loop of module names stays an import-system site. Approve a window or write one literal probe per name, or `try: import`. | AD-2231 |
| `importlib.metadata.version(...)` keeps its import gap. Approve a window. | AD-716 |
| `import a.b as m` with `files(m)` stays an import-system site. Approve a window or write `files("a.b")`. | AD-2231 |
| Two identical call sites in one function share one approval key and cannot be approved one by one. | See #2831. |
| A Python module that hands on a module object (a bare use, a call argument, a union of a module) keeps UNKNOWN on the rules that read the runtime namespace of that package. Import the names that you need instead of the module object, or approve the window. | AD-2106. EE re-measurement: #2980. |

## Release verification

1. Run `npm ci --prefix src/studio` on the candidate checkout first. Without the Studio dependencies, the system check reports 87 unresolved modules and UNKNOWN verdicts (#2976).
2. The system check of ArchKeel on itself gives zero UNKNOWN under `static_structure` ([AD-4112](docs/architecture/decisions/ad-4112-static-component-contract.md)). On main `7ca02d0e` (21 December 2026, installed wheel, compiler facts on), 134 evidence gaps, 168 runtime windows and 3,886 undecided accesses remain open observations; they decide no rule. 134 of the windows come from the evidence gaps and 34 from compiler indirect calls, so do not add the two counts.

## Migration

When you upgrade from an earlier 5.0 build, ArchKeel rebuilds existing stores
once because the store keys changed (#2997). You do not need to delete them.
For a Python-only project, a change to the host Rust toolchain no longer
invalidates the store. For Rust and mixed projects with Rust navigation
enabled, a change to the Rust standard library source path still invalidates
the Code store.

1. Install a platform wheel. Run `archkeel --version`.
2. Replace each removed command and option in your scripts with the table above. Keep 4.0.1 for `check`, amendments and `--against`.
3. Read `status`, `outcome` and `exit_code` of the JSON. Exit 1 is FAIL. Exit 2 is a refusal. Exit 3 is UNKNOWN.
4. Run `archkeel validate --json` in CI (use `archkeel init` first if the repository has no configuration).
5. Replace baseline ratchets with contract rules (`limit`, cycles, coupling and facade budgets).
6. Read each UNKNOWN in `frame.gaps` and fix the cause.
7. Replace an import of `archkeel.*` with a subprocess call.
8. Move a `collector_argv` setting to a collector that the core provides, or remove it.

---

# ArchKeel 4.0.1 — Exact dependency rules and typed controls

Declare narrower component APIs and check more native source evidence.

## Highlights

- **Exact dependency intent.** Opt-in contract **3.4.0** adds exact module
  selectors; **3.5.0** can forbid an import namespace even after its module has
  been removed. Contract **3.6.0** adds caller-scoped Python module-object grants without
  publishing named symbols. `requires.through` also checks exact `module:Symbol`
  ports. Unexpanded wildcard names remain UNKNOWN when an exact symbol is required.
- **Substantive responsibilities.** Architect-attributed components containing
  only `TODO`, `TBD` or `placeholder` markers now receive
  `responsibility.missing`. Validation exits 2; agent drafts remain accepted.
  Non-placeholder prose still does not prove that a responsibility is correct.
- **More precise native controls.** Python observes supported literal equality,
  membership, `match`, stable imported constants and guarded Enum values at their
  actual lexical owners, preserving physical source lines. TypeScript/JavaScript
  observes written string comparisons and switch cases as PARTIAL evidence:
  witnessed violations can FAIL, while an empty inventory cannot prove PASS.
  Dart local callables retain lexical precedence over imported names.
- **Shared control types.** Covered Core, collector and browser boundaries use
  owned nominal vocabularies, checked ingress and native regression guards.
  This is a bounded migration; remaining string-control work in
  [#542](https://github.com/rapiddweller/archkeel/issues/542) stays open.
- **Less repeated collector work.** Python member-escape propagation indexes
  dotted prefixes once per convergence pass and preserves live binding updates.
  This removes repeated per-import scans; it does not guarantee a runtime budget
  on every project or runner.
- **Report and review corrections.** Published browser assets include the current
  runtime. Module views reuse the report graph already derived by their caller.
  Direct UML scopes use more edge spacing. Repeated-logic review
  candidates can distinguish complete, resolved call sequences; ambiguous
  evidence retains the candidate and proves no runtime equivalence.

## Release verification

The 4.0.0 tag did not reach PyPI: the full gate caught a Windows checkout failure
before the collector-safety tests ran. Fetching all branch refs tried to create
an `aux/...` path; Windows reserves the name `AUX`. Those jobs now fetch only the requested
ref. Both Python versions, collector-safety tests and the publication gate remain
required. Native TypeScript mutation fixtures also read and write UTF-8 explicitly
instead of depending on the Windows locale. Flow source and runtime assets retain
LF line endings so packaged source checksums remain valid on Windows.
The public 4.0.0 tag is retained.

## Upgrade from 3.0.1

```sh
uv tool upgrade archkeel
```

**Upgrade strict readers and collectors together.** New TypeScript observations
can include a `constructs` section that the 3.0.1 report reader rejects. This is
an incompatible profile expansion and requires the new package major. SourceFacts
and protocol remain **3.0.0**, ArchitectureIR/Delta **2.0.0**, and command-result
**8.0.0**; unchanged version numbers do not make the new profile readable by an
older Core. Existing legacy TypeScript receipts remain supported by this release.

CLI options, configuration and documented `archkeel.api` exports retain their
interfaces. Existing contract versions remain supported; older releases reject
the new opt-in contract fields. Analyzer corrections can change findings and
identities: re-observe both revisions with the same package before comparing
snapshots. Saved reports retain their original evidence.

Static evidence still does not establish compiler parity, runtime correctness or
complete language coverage. See [known limits](docs/known-limits.md),
[dependency rules](docs/rules.md) and the [compatibility policy](docs/reference.md).

# ArchKeel 3.0.1 — Scoped proof and quieter reports

Check the rules whose evidence is complete, while keeping real analysis limits visible.

## Highlights

- **Scoped Dart and TypeScript rule proof.** An unrelated source-resolution gap no
  longer makes every `complete_requires` rule UNKNOWN. Complete, authenticated
  dependency scopes can PASS; unresolved imports still block their owning scopes
  and affected ancestors. Known violations remain FAIL even when the observation
  is incomplete. Global coverage and exit codes retain their uncertainty.
- **More precise native declarations.** Dart named constructors use their lexical
  owner once, matching the independent Compass Target. Complete direct-member
  inventories retain local proof despite unrelated gaps. TypeScript now observes
  named constructor parameter properties, supported decorated member inventories
  and module-level array constants, and distinguishes type/value namespaces.
  Runtime-generated members, dynamic imports and ambiguous bindings remain UNKNOWN.
- **Quieter report inspection.** The unselected fact sheet summarizes boundary
  permissions; selecting a component or member shows its relevant records. The
  complete audit stays available, grouped by rule and revealed in batches of 20.
  Structure overview replaces size-based review questions with neutral measurements.
- **Less rendering work before interaction.** Health check builds its module matrix
  when opened, and closed module lists defer their links. Permission details are
  constructed on demand. Evidence, canonical JSON, offline links and verdicts stay
  available without rendering every detail up front.
- **Smaller agent responses when requested.** `validate --compact-open-decisions
  --json` returns observed undecided crossings with exact total/completeness fields.
  Default validation output retains every open pair. Large collector replies can
  use the explicit `collector_output_limit_bytes` setting; the default stays 64 MiB.
- **Clearer internal ownership.** Proof issuance and replay share one binding
  definition. Command-view preparation is separate from authenticated projection;
  seven focused format owners back the compatible codec facade. Historical
  full-policy test copies are replaced by a small fixed compatibility fixture.

## Release verification

The 3.0.0 tag was not published to PyPI: the full release gate caught an older
corpus test that assumed every valid contract was version 2.1 without UML. The
check now preserves each input version, UML presence and semantic round trip,
and runs in the required Core sample. Product parsers, schemas and policy remain
unchanged by this correction.

## Upgrade from 2.0.0

```sh
uv tool upgrade archkeel
```

Pin strict command-JSON consumers to the bundled **command-result 8.0.0** schema (in the git tag `4.0.1`; ArchKeel 5.0 retires the `command-result` schemas, see AD-3428).
It accepts existing version 6/7 results and adds traceable FAIL for an incomplete
report, including filtered views that retain the global verdict. Version 6/7
schemas remain unchanged and reject that newly permitted combination. This
consumer-visible format change is why this release uses a new package major.
Exit 2 still means the observation cannot certify complete evidence; it can coexist
with a confirmed violation and must not be treated as PASS.

CLI options, configuration, `archkeel.api`, supported contract versions,
SourceFacts and ArchitectureIR/Delta formats retain their interfaces. Analyzer
corrections change recorded identities and findings: re-observe both revisions
before comparing snapshots. Existing saved reports retain their recorded evidence;
they do not acquire missing native proofs by being opened with the new CLI.

Compass and Nest demos retain source gaps and dynamic behavior as UNKNOWN. The
release does not establish compiler parity, runtime correctness or complete UML
conformance. See [known limits](docs/known-limits.md), the
[report guide](https://github.com/rapiddweller/archkeel/blob/4.0.1/docs/report-visual-system.md) and [demo catalog](https://github.com/rapiddweller/archkeel/blob/4.0.1/docs/architecture-demo.md).

# ArchKeel 2.0.0 — ArchQ Explorer and exact permissions

Architecture checks for coding agents.

- **ArchQ Explorer replaces the previous report navigation.** The report opens
  with the new Explorer embedded. Fullscreen expands the same view; Restore
  preserves selection and zoom. Offline module and member pages share its controls.
- **Find and explore recorded evidence.** Search components, modules and rules;
  browse sortable Objects, inspect Health check, or highlight authorship, layer
  and evidence perspectives. Pointer zoom, keyboard shortcuts and SVG, Mermaid
  and link export support review. As-Is, Target and Diff retain the same recorded
  verdicts, UNKNOWNs and source links. No new runtime dependency is required.
  See the [report guide](https://github.com/rapiddweller/archkeel/blob/4.0.1/docs/report-visual-system.md) and
  [Explorer work](https://github.com/rapiddweller/archkeel/issues/467).
- **Exact native boundary permissions.** Opt-in contract schemas **3.0–3.3**
  add source-and-body-bound alias permissions, heterogeneous typed-map unions
  with exact key-alias proof, directly written literal map arms, and explicit
  bare-map permissions at exact DTO fields or registry parameters. Separate
  depth selectors accept only the supported native object leaves. Metadata
  fields, sibling findings and UNKNOWNs remain independently checked.
  See [boundary rules](docs/rules.md#interfaces-and-types).
- **Compatibility stays explicit.** Supported **2.1–2.3** contract schemas and
  serialization without the new bindings remain unchanged. Existing contracts
  are not rewritten; older readers reject unsupported opt-in schemas.
- **Unproven alias bodies stay UNKNOWN.** They do not justify body-dependent findings or
  grants. Proven literal findings remain; ordinary permissions cannot bypass
  uncertain alias proof by changing union order.
- **Explicit Callable signatures.** Proven stdlib argument lists and results use
  the existing boundary checks. SourceFacts **3.0.0** carries neutral TypeList
  facts; versions 1/2 retain exact round trips and reject that new shape.
- **Direct stdlib TypedDict fields.** Proven declarations check every key,
  including underscore keys. Broad fields fail; unproven providers remain UNKNOWN.
  Public model fields also retain proven type-name reach during validation.
- **Full reports retain every recorded UNKNOWN.** `report --only architecture
  --full --json` exports complete original records, including IDs, details and
  evidence references, even with a component filter. Full architecture output uses schema
  **2.0.0**, with command-result schema **7.0.0**. Compact architecture output
  remains **1.0.0**; published legacy **6.0.0** result schemas are unchanged.
  Empty and unavailable evidence remain distinct. See [CLI reference](docs/reference.md).
- **Static proof fixes.** Supported quoted builtin annotations retain their
  original positions; proven stdlib overload re-exports expose all declared
  signatures; property setters retain their own local binding scope. Safe
  annotation carriers and nullable DTO paths preserve supported alias and field
  proof. Unsupported or ambiguous forms retain UNKNOWN.
- **Review the exact permission.** ArchQ Explorer distinguishes declared and applied
  permissions and links evidence to members. Reset and fit controls are labelled
  consistently; rejected offline routes retain the complete URL until explicit
  recovery.

Accepted native values remain opaque. These checks certify neither serialization,
materialization, type closure nor runtime correctness. Product listings use
ArchKeel and “Architecture checks for coding agents”.

# Archkeel 1.1.2 — Bind native allowances to exact signatures

- **Nested map allowances stay bound to the root annotation.** An `Annotated`
  wrapper cannot reuse the inner-map or native-value permission for an unwrapped
  `Mapping[str, list[dict[str, object]]]` signature. Outer-map permission remains
  separate; aliases, DTO fields, unions and unproven bindings do not qualify.
  See [AD-217](docs/architecture/decisions/ad-217-nested-map-allowances.md).
- **JSON Schema agrees with the parser.** A selector with `mapping_depth`
  requires an empty `field_path`. Omitting `field_path` still means the direct
  signature; a nonempty DTO path is rejected.
- **Exact native Iterable elements.** Direct and proven facade signatures can
  permit one `object` element in `Iterable[object]`, optionally unioned with
  `None`. Match the callable, parameter or return position, complete annotation,
  empty `field_path` and `container_depth: 1`. The `typing` or `collections.abc`
  origin and builtin `object` must be proven. Aliases, DTO fields, wrappers,
  other collections, additional union arms and repeated opaque leaves do not
  qualify. See [AD-218](docs/architecture/decisions/ad-218-native-iterable-elements-use-proven-signatures.md).

Accepted native values remain opaque. These allowances prove neither
serialization nor materialization nor type closure. Contract and result schema
versions are unchanged.
Open gaps remain for [native Properties map unions](https://github.com/rapiddweller/archkeel/issues/438),
[heterogeneous typed-map unions](https://github.com/rapiddweller/archkeel/issues/439),
[static overload re-exports](https://github.com/rapiddweller/archkeel/issues/440),
[quoted builtin annotations](https://github.com/rapiddweller/archkeel/issues/441)
and [report-view traceability](https://github.com/rapiddweller/archkeel/issues/445).

# Archkeel 1.1.1 — Exact native mapping allowances

`boundary_types` can now prove the alternatives in an inline union such as
`dict[str, str] | dict[str, object] | None`. An exact annotation allowance permits
the two outer maps; a separate `container_depth` allowance permits one proven
native value. The same rule applies to a uniquely declared DTO field.
Aliases, unknown arms, ambiguous fields and simultaneous maps still grant nothing
through that union selector.
Accepted native opacity does not prove type closure. Contract and result schemas
keep their versions. See [AD-216](docs/architecture/decisions/ad-216-native-mapping-alternatives.md).

For one proven `Mapping[str, list[dict[str, object]]]` boundary, the new optional
`mapping_depth: 2` permits only the inner map. Add `container_depth: 3` to permit
only its native `object` value. Outer map permission remains separate. Aliases,
wrappers, unions and ambiguous or shadowed bindings do not qualify. See
[AD-217](docs/architecture/decisions/ad-217-nested-map-allowances.md).

After successful package publication, the release pipeline starts full
verification on Main when the tag still points to its current commit. If that
run passes, it publishes the verified report gallery.
The report timing guard allows 120 seconds to absorb measured runner variance;
the generated-output limit is unchanged.

# Archkeel 1.1.0 — Dart UML and project-scale architecture reports

Inspect Dart declarations and UML without a Dart SDK, and explore larger
architecture reports through components, modules and members.

## Highlights

- **SDK-free Dart UML.** Observe classes, mixins, enums, members, signatures and bounded
  source relationships through the Python installation. A pinned Tree-sitter grammar
  replaces the SDK dependency; missing resolution and dynamic behavior remain UNKNOWN.
- **Complete-project demos.** Explore pinned Flutter Compass (111 Dart files), Python
  RealWorld (72 modules) and Nest RealWorld (41 prepared TypeScript inputs). Their Targets
  define responsibilities, nested components, module relationships and principal UML
  member scopes. Source-only variants demonstrate violations and analysis limits.
- **Readable architecture maps.** Relationship-driven ELK layouts arrange components and
  modules hierarchically. Nested ownership groups and colors help navigation; closing
  Details releases the diagram space. Target navigation and asynchronous detail layout
  retain the selected scope across views.
- **More precise evidence.** TypeScript resolves supported package-export cases and retains
  uncertainty for incomplete or ambiguous source facts. Native DTO value allowances can
  select an exact `field_path` and `container_depth` without permitting other positions.
- **Safer amendment output.** Failed or colliding amendment destinations retain widening
  findings. Baseline and graph outputs cannot silently overwrite amendment evidence.
- **Less repository churn.** Generated self-observation snapshots no longer require
  committed updates. Normal CI uses focused checks; exhaustive language, platform and
  report verification runs nightly and before release publication. Report artifacts expire
  after one day, with older retained report artifacts pruned by the cleanup workflow.

## Upgrade from 1.0.0

```sh
uv tool upgrade archkeel
```

Python, TypeScript and Dart analysis use the installed Python package. Dart no longer
needs an SDK, `DART_EXECUTABLE` or `archkeel-dart-setup`. Scans do not download packages
or modify the scanned project. Building or running a Flutter app still requires Flutter.

The Dart migration intentionally drops the legacy `archkeel-dart-directives` producer.
Re-observe both revisions with 1.1.0 before comparing Dart snapshots. This is an explicit
exception to the [1.x compatibility policy](docs/reference.md).
Schemas now accept Dart `mixin` entities and `mixes_in` relationships, while retaining
their existing version identifiers. Update strict enum consumers and pin the CLI,
collectors and bundled schemas together; do not mix the old and new Dart evidence.

## Limits

Static analysis does not prove runtime dispatch, live object identity or complete call
coverage. Compass still has source-resolution gaps; Python RealWorld retains incomplete
class and inheritance evidence; Nest retains unresolved dynamic imports and framework
semantics. The demos show these limits, not compiler parity or verified Flutter execution.
See [demo evidence](https://github.com/rapiddweller/archkeel/blob/4.0.1/docs/architecture-demo.md) and [known limits](docs/known-limits.md).

# Older releases

See the Git history and the GitHub releases.
