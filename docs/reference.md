# Archkeel reference

For a gate that moves from 4.0.1 to 5.0, see [the migration guide](migration-4-to-5.md).

## State of `main`

This page describes the development checkout. Studio and the MCP server are
available from this checkout. The build on `main` does not expose them.

The Rust core `archkeel-core` is the only decision path (AD-432, issue #880).
The Python engine is deleted. The shell reads the arguments, starts the core and prints its frame.

| Command | In this checkout |
| --- | --- |
| `validate`, `report` | Verify with an existing configuration and Contract. Missing required input gives a refusal without a verdict. See [the core path](#the-core-path). |
| `skill install claude\|codex` | Served by the shell. It writes the skill file. |
| `init` | Drafts a configuration and Contract from the folder layout without running Verification or replacing files. See [onboarding](onboarding.md). |
| `studio` | Opens the [local Explorer](explorer.md). `explore` is an alias. Without a Contract, Studio opens Discovery. With a Contract, it verifies; if the core finds no single project, it opens Discovery and shows the reason. A rescan chooses the mode again. The core uses the scan configuration or detects one unambiguous project from its manifests. Use `--discovery` to inspect source without a verdict even when a Contract exists. |
| `mcp` | Starts the [MCP stdio server](explorer.md#connect-an-agent) for `--root PATH`. |

The core supports Rust, TypeScript, Python and Dart. See [known limits](known-limits.md)
for the evidence each collector can provide.
A config without `language` selects the Python profile. There is no partial PASS.
Removed 4.0.1 commands (such as `check`) and options (such as `--baseline`, `--write-baseline`,
`--against`, `--amendment`, `--only`, `--input`, `--write-graph`) fail as unknown arguments with
`invalid_input` and exit 2 ([baselines](#baselines)).

Release 4.0.1 has the Python engine: `check`, `init`, full reports and baselines for Python,
Dart and TypeScript projects. It has no Rust profile, `explore`, Studio, stories or views.
Its documents are at the [tag 4.0.1](https://github.com/rapiddweller/archkeel/tree/4.0.1/docs).

## Configuration

The Rust collection runner validates `archkeel.toml`. The source suffixes of the
languages are one file, [`data/archkeel-source-suffixes.txt`](../data/archkeel-source-suffixes.txt),
read by the Core
([AD-738](architecture/decisions/ad-738-one-data-file-owns-the-source-suffixes-of-both-languages.md)).

The Core and the onboarding draft use the same
[Python test patterns](../data/archkeel-python-tests.txt).
A trailing slash names a directory. Other patterns match file names.

The options of `archkeel.toml`:

```toml
[scan]
roots = ["src"]
namespace = "app"
```

The contract tree is found from the root: the node files `.archkeel.json`. The key `contract` was
removed in 5.0; a configuration that holds it is refused by name.

The runner validates these keys and refuses an unknown key by name. `roots` and `namespace` are
required. `namespace` is an ASCII dotted prefix: each part starts with a letter or `_` and holds
letters, digits or `_`. Only Python accepts an empty namespace, which selects import roots. For
Dart, use the pubspec name. `import_roots_ambiguous = true` marks Python import roots as
ambiguous, so uncertain local targets stay unresolved. It is valid only for Python with
`namespace = ""`. `assembly_manifest` and `assembly_page` are TypeScript only and come as a
pair: the ordered assembly manifest and the emitted HTML page that loads the assembled script
([AD-3014](architecture/decisions/ad-3014-bind-assembly-scope-to-a-selected-page.md)). Paths are
safe POSIX paths relative to the repository: no absolute path, colon, glob syntax, NUL or `..`.

Roots are repository-relative, nonoverlapping and not globs. With Python
`namespace = ""`, module names are relative to their import roots. The
[draft guide](onboarding.md) describes how ArchKeel finds those roots. Optional `language` is `rust`, `typescript`, `python` or `dart`; a missing value
selects `python`. TypeScript also uses `tsconfig`; roots may be files or directories.
Inputs must exist inside `--root`.

For Python, set `python` in `[scan]` to a target version that the project supports.
Automatic selection from `requires-python` needs a numeric `>=` lower bound and accepts a numeric
`<` upper bound. ArchKeel selects the first supported standard-library version in that range.
The tables cover Python 3.11 through 3.14. With no requirement, the default is 3.14.
The collector does not run an interpreter or read `PATH`.
The summary names the analysis target and the Ruff grammar separately.
Unread requirement forms and unsupported analysis targets are refused.

An explicit component `inside` mounts a child contract over the same scan. Its path is
relative to `--root`, not to its parent contract. `validate` and `report` read all mounts
through the core. Labels and rule IDs are mount-qualified; each mount keeps its own source domain.
The shell checks the SHA-256 of every contract file. A changed, linked, missing or unsafe
nested file cannot produce PASS. See [nested intent](rules.md#nested-and-independent-intent).

Verification excludes recognized test sources in `report`, `validate`, Studio and MCP.
Remove `exclude_test_sources = false` before verification. Use Discovery to inspect tests.

For Rust, declare test-only Cargo features in the owning package:

```toml
[package.metadata.archkeel]
test-features = ["fixture"]
```

The `all-features` configuration covers all features in the selected scope.
Verification checks Cargo's production artifacts in both profiles. A test feature
enabled by a production dependency or a default feature invalidates the exclusion.
Without compiler evidence the declaration cannot prove that the source is test-only.

The result names the excluded paths for each language.
The rules use test naming conventions, not proof that each file is a test. Check the named paths
before relying on the verdict. The Explorer `verdict` answer gives `excluded_sources`,
`excluded_paths` and a `scope` note.

For Python, a file under a `test`, `tests` or `__tests__` directory is a test source. A file named
`test_*.py` or `*_test.py` is a test source too, unless the contract root sets `scan.exclude`.
A project that sets scan.exclude declares its test sources. The file-name convention then does not apply.

For Java and Kotlin, a file below a `test` or `tests` directory is a test source. A file of a Maven or
Gradle test set, `src/test/<java|kotlin>` or `src/<x>Test/<java|kotlin>`, is a test source too.
For example, `"scan": {"exclude": ["tests_ce"]}` keeps the production module
`engine/test_result_exporter.py` in the scan.

An import from production code into an excluded test source stays UNKNOWN. The gap names the
importer and the module, and says "If <module> is production code, declare your test sources in
scan.exclude". `excluded_sources` names the excluded files.
For Dart, this option excludes `.dart` files under `test` or `tests` within a selected root,
and files whose names end in `_test.dart`. It also excludes a root named `test` or `tests`,
unless that root is a Dart package directory.
It does not classify a nested Dart package directory as a test only because of its name.
The result names each excluded file. A scope with only excluded Dart files stays UNKNOWN.

Use `bundler = true` for TypeScript only if the bundler follows the tsconfig
`paths` mapping. ArchKeel checks that TypeScript resolves the same target
through that mapping. A different `moduleResolution` than `bundler` leaves
a gap. The scan records the feature `bundler-mode-v1` when active.
An existing relative style, image or font import can give a `bundler:asset`
edge at its exact path. JSON inputs use the compiler settings.

Named ES imports can prove exact local ports when the destination has one witnessed
runtime declaration and a direct or same-name export. Import aliases retain that
source identity. Defaults, namespaces, re-exports and ambiguous/missing bindings
remain unproved for exact ports. Global reads in modules retain UNKNOWN when their
binding cannot be established. This establishes a source dependency, not runtime
immutability or dispatch.

### Root and configuration

Without flags, a run reads the nearest `archkeel.toml` at or above the current folder inside the
Git work tree, and its folder is the root; without one it uses the top of the work tree.
`--config PATH` is read from the current folder, as each command line tool reads a path; a file
that is not there is refused with the path that was tried. Its folder is then the root, unless its
`[scan]` names another with `root` (`"."` or a path of `..` parts, such as `root = "../.."` for
`src/archkeel/archkeel.toml`). A system run reads the contract tree from the root. With `--root`,
a relative `--config` is read below that root, and a `--config` outside the root is refused. The first text line and the JSON result (`root`,
`config`) name the root and the configuration of the run
([AD-776](architecture/decisions/ad-776-a-relative-config-is-read-from-the-current-folder.md)).

Each language runs its own
collector inside the core. A scan with `collector_argv` gives at most UNKNOWN, because an external
collector cannot prove a rule ([AD-344](architecture/decisions/ad-344-only-a-producer-that-the-host-trusts-can-give-pass.md)).

Collector stdout defaults to a finite 64 MiB limit; protocol 15.0.0 replies are
zlib-compressed, so the limit counts compressed bytes and the decompressed size is
bounded at 16 times the limit. Large valid scopes may set
`collector_output_limit_bytes = 268435456` (256 MiB) in `[scan]`. The value must
be a positive integer no greater than `sys.maxsize // 16`; it changes transport
capacity, not source scope or protocol validation. Larger replies also require
more memory to decode and assess. Existing configurations retain the default;
stderr and execution time remain bounded.
See [AD-224](architecture/decisions/ad-224-configurable-collector-output-limit.md).

The collector deadline defaults to 300 seconds. A large repository that times out may set
`collector_timeout_seconds = 900` in `[scan]`; the value must be a positive integer no larger
than the platform's thread timeout limit. It changes only how long a collector may run; a
timeout still exits without a complete observation.

### Request Rust compiler facts

Explore opens without a project compiler build. Startup, Discovery, ordinary rescans
and Code indexing must leave the optional Rust compiler facts stage off. A contract,
a missing target or a query for callers is not a request. A freshness check may
recognize a previously authorized snapshot without starting a new build.

Use a separate verification request for a trusted project. Cargo can execute
build scripts and procedural macros. Do not export permission for a whole session.

| Entry point | Explicit request |
| --- | --- |
| MCP | Call `collect_compiler_facts()` on a live verification session with a rescan recipe. |
| Local REST API | Send `POST /api/v1/contract/collect-compiler-facts` through the local Studio server. Studio asks for confirmation. The ordinary rescan route does not opt in. |
| CLI | Scope permission to one command, for example `ARCHKEEL_ALLOW_BUILD=1 archkeel validate` in the project root. This is an environment setting, not a CLI flag. |

For MCP and REST, the explicit operation permits collection if the operator has
not set a policy. Any set value except `1` blocks it. Permission is scoped to the
Core child. A separate CLI verification can inherit `ARCHKEEL_ALLOW_BUILD=1`.
The CLI does not distinguish an inherited value from a one-command setting.
The repository's `make self-check` explicitly enables it for system verification.
Once authorized, the Rust verification stage can collect compiler evidence even
for a layout-only contract. Changing a rule is not a request for a build.

Without permission, a Rust verification can record `operator_not_allowed`.
A missing compiler witness cannot prove compliance. A written violation may
still be decisive. The `rust_type_reach` key in `[scan]` is refused.
See [AD-1130](architecture/decisions/ad-1130-the-operator-allows-the-build-of-a-scanned-repository.md)
and [AD-3426](architecture/decisions/ad-3426-one-path-for-the-compiler-evidence-of-a-rust-scan.md).

### Embedded language tools

TypeScript scans and the [code index](explorer.md#find-callers-and-tests-for-a-change)
use the embedded TypeScript 7 compiler and its standard library. No Node installation
or project compiler is required. Supply a valid tsconfig. Unsupported options
stop the scan. Use the diagnostic codes to update the project configuration.

The compiler selects the project files. Set `typescript_declarations = true`
in `[scan]` to request the exported declarations and re-export aliases.
The code index also selects test sources outside the tsconfig selection.

The host limits the memory of each collector to 4 GiB ([AD-319](architecture/decisions/ad-319-a-collector-process-has-a-memory-limit-and-a-checked-adapter-version.md)).
Linux limits address space and Windows limits committed memory. A collector that runs out of
memory gives an `execution_error` that names the limit. macOS has no memory limit.

## Results

The `--json` result of a verdict is a frame of the generated schema
[`archkeel-core-frame-2`](../schema/archkeel-core-frame-2.schema.json); a refusal follows
[`archkeel-core-refusal-1`](../schema/archkeel-core-refusal-1.schema.json) (AD-3428).
Rule PASS needs completed scope evaluation and sufficient evidence; permission
rows are DECLARATION. Known violations remain FAIL alongside UNKNOWNs. Report
expectations are n/a. Filtering and baseline display do not change canonical facts.
Read `WINDOWS-ACCEPTED` as well as the project rules. See
[doors and windows](../README.md#doors-and-windows) for open windows and approved assumptions.

### Exit codes

| Command | 0 | 1 | 2 |
| --- | --- | --- | --- |
| `validate`, `report` | PASS: the core decided each rule and no rule fails | FAIL: a rule fails | UNKNOWN: a rule or a part is not decided. Or a refusal: nothing was decided |
| `skill install` | Instructions written | — | Target could not be updated |
| Unknown command or option | — | — | Typed refusal `invalid_input` |

Exit 0 needs a frame of the core. No path of the shell gives exit 0 for `validate` or `report` without it.
Each JSON result starts with `command`, `outcome`, `status` and `exit_code`
([AD-735](architecture/decisions/ad-735-the-draft-step-has-one-outcome-and-runs-after-the-core-is-found.md)).
`outcome` is `verdict`, `collect_refused`, `command_refused`, `delivery_failed` or `completed`
(`init`, `skill`; their `status` is `null`).
In JSON, a refusal has the field `refusal` with `kind` and `message`. A command refusal has no frame. A collection refusal or a failed file write keeps its frame. In text, it starts with `REFUSED:`.
The result of a run that gave a frame also has `refusals`, which lists each refusal in order;
`refusal` is the first. A run that could not write a file keeps its frame.
A core verdict exits 0, 1 or 3. A refusal, and a file that was not written, exit 2.
A gap has `kind`, `subject` and `reason`. A rule kind without a port is UNKNOWN with the gap `rule_kind_not_ported`.

<a id="core-only-architecture-gate"></a>

## The core path

`archkeel validate` and `archkeel report` use `archkeel-core scan` for Verification (AD-432, AD-422).
They never draft configuration or Contract files. Run `archkeel init` when you want a draft.
`--no-init` is accepted for compatibility and has no effect.
The core reads the configuration and the Git state, collects the source and decides the architecture rules.
The shell prints the frame. PASS and CONDITIONAL PASS exit 0, FAIL exits 1, and UNKNOWN exits 3.
A refusal, inconsistent result or failed delivery exits 2. UNKNOWN is not a pass.
The shell also compares the root, the commit and the dirty state of the frame with its request.
A difference is a refusal. The rule rows are trusted to the located core binary.

`--core-only` is accepted and changes nothing. `ARCHKEEL_CORE_ONLY` and `ARCHKEEL_NATIVE_CORE` are ignored.
Removed 4.0.1 options such as `--native-core` and `--html` fail as unknown arguments (`invalid_input`, exit 2).
`validate --timings FILE` and `report --timings FILE` write the seconds of the phases of the core as one JSON file
(`prepare`, `collect`, `validate`, `evaluate`, `render`, `join` for a system run, and `core_seconds`, measured with a
monotonic clock, AD-878). `core_seconds` is the time inside the core, not the time of the whole command.
`prepare` includes compiler-facts preparation for an authorized verification that requests it.
Standard output, the verdict and the report do not change. A scan that the core refuses, also in one part of a system
run, writes no file. `--timings` creates a new file and never replaces one: a name that exists (also as a link) is
refused before the scan, and so is a name that `--output` also names. Give each run a new
name, for example `--timings "timings-$(date +%s).json"`.
`report --json` gives the verdict frame as JSON, and `--text` gives the text summary.
Neither stdout form is a complete `architecture.json` or an HTML report.
`report --topology` adds a bounded `topology` section: components, modules, edges, completeness, budgets
and the rules that cite each edge (AD-464). Without the option the frame and its time do not change.
The section also states the declared structure: the `layer` and the public surfaces of each component,
each `requires` with the number of observed imports, and each `layer_order` (AD-594).
Each module names the language of its collector, and each component its responsibilities (AD-606).
A total over a budget sets `truncated` and keeps the exact total. The section never changes a verdict.
`topology.complete` means only: the scope is complete and no list is truncated. It is not the verdict
and does not mean that the run has no gap: an UNKNOWN run can show `complete: true`.

`report --output PATH` writes the core JSON frame (`--format json`, the default) or a Markdown guide (`--format markdown`, AD-1121).
Without `--output`, `--format` is refused and no file is written.
`--format markdown` renders the components, their responsibilities, the requirements and the layer orders from the topology of the core frame and adds no verdict.
Interactive views live in [ArchKeel Studio](explorer.md), which replaces the standalone HTML report.
Verdict exits follow the exit table: UNKNOWN exits 3, FAIL exits 1, and PASS exits 0.
If the report file cannot be written, stdout still shows the frame verdict with typed `io_error`, exit 2.
Exit 2 replaces exit 1 of a FAIL: a run that cannot deliver the requested file is not a clean FAIL.
The parent must exist. Ancestor links are allowed, including `/tmp` on macOS; the resolved parent is pinned once.
A final-component link, directory or special file is refused. Empty and `.` output paths refuse before the scan.
`--output -` refuses: standard output is not a file target; omit `--output`.
An existing regular file is replaced atomically.
This safe file output requires POSIX directory handles; other platforms refuse file output.
`validate --output` stays refused, as release 4.0.1 did not have it. See AD-440.

### Baselines

The violation baseline is retired in 5.0 (`--baseline`, `--write-baseline`, the baseline file and the
`baseline` object of the result). Both options are removed and fail as unknown arguments (`invalid_input`, exit 2),
and the core refuses unknown request fields. A rising measure used to fail against the baseline. The
replacement is the verdicts of the rules themselves: the cycle rules, `limit` and the coupling and
facade budgets (`max_names`). A numeric ratchet is not carried into 5.0. The measurement budgets
`declarations.measurement_budgets` are retired with it, because they had no value of their own.

The `check` command is removed (`unknown command 'check'`, `invalid_input`, exit 2). Use `archkeel validate --json`. No failure falls back to Python.

The shell looks for the core only below its own package: `archkeel/_native` with a SHA-256 file,
else `src/engine/target/release/archkeel-core` of the checkout that holds the package below `src/`, else its debug build.
An installed package has no checkout and uses only `archkeel/_native`.
The digest finds a damaged or wrong file. It does not stop a party that can write both files,
and the binary can change between the check and its start.
It never reads the scanned project, the current directory or `PATH`. Install the prebuilt wheel with `uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel>=5.0.0.dev0'`. In a source checkout, build the core with `make core`.
A platform wheel carries the core and its digest in `archkeel/_native` (AD-436). No release carries it yet.
A package without the core refuses with `core_binary_not_found`.
The scan reads Git through the fixed system executable, not PATH. Missing Git is a named refusal.

The repository survey refuses a root with more than 1 GiB of file bytes or more than 100,000 entries.
Below a directory that holds a `CACHEDIR.TAG` file with the standard signature, the survey does not
count the file bytes, and it counts the entries against a separate limit of 1,000,000.
Cargo writes this file into `target/`. The rule selects no source
and hides none: a source file below such a directory is still collected when the project names it.

## Plugins

Plugins reuse the CLI skill. New [GitHub releases](https://github.com/rapiddweller/archkeel/releases)
include `archkeel-plugin-<version>.zip` and its SHA-256 checksum. The ZIP contains
both plugin manifests and the canonical skill; install the CLI separately.
The repository root is the plugin: `.claude-plugin/marketplace.json` and
`.agents/plugins/marketplace.json` list it with `source ./`. Directory listing and
host activation remain separate acceptance steps.
