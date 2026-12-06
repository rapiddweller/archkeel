# OWNERSHIP: rule A applied to our real repository (revised)

Revision note: decision 1 of the owner removes my earlier recommendation of a checked file mapping (option O3): it would be a permanent second ownership mechanism. Section 7 now states facts and leaves the decision to the owner. Section 8 is a reference model of rule A run on the real files (`evidence/scripts/ownership_example.py`).

Repository: `archkeel-integration`, commit `a2deb2e0b` (`lead/react-studio-int`). Nothing in the repository was changed.
Tags: **FACT** = file:line or command output. **HYPOTHESIS** = my reading. **NOT VERIFIED** = not proven.
Scripts: `scripts/flatmap2.py`, `scripts/crate_parts.py` (read-only; they print the numbers below).

## 1. Short answer

1. FACT: The repository has **no** `.archkeel.json` outside `fixtures/`. The real architecture is four **flat** contracts with 120 components in total.
   Native 75, shell 25, studio 15, browser 5 (`native/architecture-contract.json`, `docs/architecture/target/shell-contract.json`, `studio/architecture-contract.json`, `docs/architecture/target/browser-contract.json`).
2. FACT: A flat component binds to code by **module names** (`packages`, `exact_modules`), not by directory (`native/model/src/ownership.rs:29-35`, `claims`).
3. FACT: Only **17 of 120** components are one directory subtree. The other 103 are file sets inside flat folders.
   Native 14 of 75 (9 whole crates + 5 sub-folders), studio 3 of 15, shell 0 of 25, browser 0 of 5.
4. HYPOTHESIS: Rule A (the directory decides) fits crate-level components. It does **not** fit the 61 sub-crate parts of `native/` unless the files move into folders (option O2). I propose no mapping; the owner decides (section 7).
   This is the main decision for the owner (see section 7).

## 2. The tree under rule A (compact)

Rule A as I apply it. `[C]` = directory with `.archkeel.json` (explicit component). A file belongs to the nearest parent `[C]`. A child `[C]` limits its parent. A file under no `[C]`, or outside every scan root, is UNASSIGNED.
HYPOTHESIS: I read "authorized scope" as the union of the four real `scan.roots`. Rule A does not say this. The owner must confirm.

```
repo root (4117 tracked files)
├─ [C] root `archkeel`                      owns: files under scan roots with no child; also holds the rules
│   ├─ src/archkeel/          [C] shell     67 files (61 source)         Python package
│   ├─ native/                (no node)     8 workspace files (Cargo.toml, Cargo.lock, archkeel.toml,
│   │   │                                   architecture-contract.json, rust-toolchain.toml, deny.toml,
│   │   │                                   clippy.toml, hatch_build.py) -> root, or UNASSIGNED (see 5)
│   │   ├─ facts/ wire/ store/ snapshot/ contract/ model/ eval/ report/ core/ collect/
│   │   ├─ python/ rust/ typescript/ dart/ dart-grammar/ pytext/ build-support/
│   │   │       each [C] = one Rust crate (Cargo.toml)         17 crates, 971 files
│   │   └─ report/assets/     [C] browser   36 files             limits `report` (child of `report`)
│   └─ studio/                [C] studio    73 files (66 under studio/src)   TypeScript
└─ UNASSIGNED: 2962 files
     docs 1140 · tests 893 · fixtures 740 · schema 88 · tools 63 · .github 10 · .archkeel 7 · skills 5 · root-level files 16
```

Counts (FACT, `git ls-files`, `evidence/ownership-example.json`; scope = the scan roots `native`, `src/archkeel`, `studio/src`): owned **1148**, UNASSIGNED **2969**, total 4117. (The earlier 1155 counted the 7 files of `studio/` outside `studio/src` as owned.)

| Owner | Tracked files | Source files (`.rs .py .ts .tsx .js .css`) |
|---|---|---|
| `native/python` | 166 | 160 |
| `native/rust` | 98 | 97 |
| `native/eval` | 89 | 88 |
| `native/contract` | 81 | 76 |
| `native/model` | 75 | 74 |
| `native/facts` | 73 | 61 |
| `native/typescript` | 69 | 68 |
| `native/core` | 63 | 62 |
| `native/dart` | 55 | 54 |
| `native/collect` | 46 | 44 |
| `native/store` / `native/report` (without assets) | 23 / 92 | 19 / 72 |
| `native/dart-grammar`, `snapshot`, `wire`, `build-support`, `pytext` | 14, 12, 11, 2, 2 | 5, 11, 10, 1, 1 |
| `native/report/assets` (browser) | 36 | 31 |
| `src/archkeel` (shell) | 67 | 61 |
| `studio` | 73 | 66 |

Findings on the UNASSIGNED set:

- FACT: `tests/` has 751 Python source files. Under rule A they are UNASSIGNED unless a `tests` component exists.
- FACT: Rust tests sit **beside** production code (`native/*/src/*_tests.rs`: 282 files). A directory cannot separate test from production code. The collector separates them (`exclude_test_sources = true`, `native/archkeel.toml`).
- FACT: UNASSIGNED is not a violation. It means "outside the measured area". The old `complete_assignment` rule (`NATIVE-ASSIGNMENT-COMPLETE`, `source: native`) fails for a module with no owner **inside** its source. HYPOTHESIS: under rule A that rule needs the same scope as the root.

## 3. Language identity: what is derived from metadata today

| Language | Real unit | Identity source today | FACT / evidence | Verdict |
|---|---|---|---|---|
| Rust | crate = `native/<dir>` | `[package].name` of `Cargo.toml`, hyphen to underscore, prefixed by `scan.namespace`: `native.archkeel_eval` | `native/rust/src/crates.rs:296` (`format!("{namespace}.{name}")`); 17 `Cargo.toml` names listed by `grep '^name'` | **Derived from metadata. Works.** |
| Python | package `src/archkeel` | Path under `scan.roots`, prefixed by `scan.namespace` (`archkeel.cli.core_text`) | `docs/architecture/target/shell-contract.json` uses `archkeel.cli.*` module names. `native/python/src/inputs.rs:18`, `reply.rs:265-285` read `pyproject.toml` only for `requires-python` and dependencies | **Not derived from `pyproject.toml` today.** The wheel target `packages = ["src/archkeel"]` is in `pyproject.toml:82`. A derivation is possible (HYPOTHESIS, not built). |
| TypeScript | `studio/src` | Path under `scan.roots`, prefixed by namespace, with escapes: `studio.studio.src.explorer_x2d_story_x2e_ts` | `studio/architecture-contract.json` (15 components, 13 use `exact_modules` of this form). `studio/package.json` has **no `name`** (only `dependencies`) | **Not derived from metadata. `package.json` cannot give an identity for Studio.** The escaped path names are ugly and unreadable for a person. |
| TypeScript fixtures | `fixtures/H-typescript` | Has `package.json` with `name` and `tsconfig.json` | `fixtures/H-typescript/package.json` | Name exists there. Correction: `native/typescript` is a **Rust** crate (the collector), not a TypeScript module. It has no TypeScript fixtures. |

Consequence (HYPOTHESIS): "derive identity from `Cargo.toml`, `pyproject.toml`, `package.json`" is true for Rust only. For Python and TypeScript the collector must first learn to read the metadata, or the contract keeps the namespace in `scan` (as `scan.namespace` today). Rule A allows "extra explicit mappings only with proven need". Studio is the proven need.

Counter-evidence run on Core (`battery6.out`, prebuilt Core, `contract_v2`):

| Case | Result |
|---|---|
| T1 folder `native/eval` with `id: evaluator` | **accepted** - Core does not tie `id` to the folder name |
| T2 technical subfolder `native/eval/src/x` without a node | accepted - it is not a component (matches rule A) |
| T5 component folder is a symlink to a directory outside the repository | the component is **not seen** (`requires unknown component "model"`) |
| T8 two components with the same `scan.roots` | **accepted** - no overlap check |

## 4. How the flat `packages` binding maps onto the directory rule

| Flat binding | Directory rule | Agree? |
|---|---|---|
| `packages: ["native.archkeel_facts"]` (whole crate) | `native/facts/.archkeel.json` | Yes: 9 crates (`facts`, `wire`, `store`, `snapshot`, `contract`, `collect`, `build-support`, `pytext`, `dart-grammar`) |
| Crate root part with `exact_modules` (`COMP-NATIVE-EVAL`: `native.archkeel_eval` + `cargo_toml`) | The crate directory | **Disagree.** The flat component is only `lib.rs` and the build manifest. Its sub-parts are siblings, not children. Rule A makes the crate the parent of its parts. |
| 66 parts of 8 crates (`eval-rules`, `eval-decide`, `model-graph`, `ts-parse`, ...) | Needs a folder for each part | **Disagree** for 61 of 66. The files sit together in `native/<crate>/src/`. |
| 5 parts that are whole folders (`py-declare`, `py-survey`, `py-unparse`, `py-tree`, `ts-tree`) | Folder with `.archkeel.json` | Yes |
| Shell: 25 parts, all `exact_modules` in `archkeel.cli.*` (45 files in one folder) | – | **Disagree** for 25 of 25 |
| Studio: 12 parts by file list, 3 by folder (`shell`, `whiteboard`, `inspector/design`) | Folder | Partly (3 of 15) |

Measured, not guessed:

- FACT: My reading of the Rust `mod` tree gives 599 modules. Every module has exactly one owner (0 unowned, 0 ambiguous). This matches the passing `complete_assignment` rule. Counts per part are in `scripts/crate_parts.json`.
- FACT: A file name does **not** give its Rust module. `#[path = "..."]` redirects 101 non-test modules (`grep -rn '#\[path' native/*/src` finds 379 including tests). Example: `native/core/src/system.rs` is the module `native.archkeel_core.dual_run.system`, owned by `core-frame` (`native/core/src/dual_run.rs:48-49`). My first mapping by file name left 77 files unowned. The `mod` walk fixed it.
- HYPOTHESIS: A directory rule for Rust must therefore read `mod` declarations too, or require "one crate directory = one module tree". It cannot use file paths alone.

## 5. Where the two models disagree, in one list

1. **Granularity.** Flat: 75 native components, 66 inside 8 crates. Directory: 17 crates (+5 folders). Information is lost unless sub-crate parts stay expressible.
2. **Cross-folder parts.** The owner says 40 collector parts cut across folders. FACT: I count 39 collector parts, entry points included (7 dart + 11 typescript + 9 rust + 12 python). The owner said 40. They have **no folder** except `py-declare`, `py-survey`, `py-unparse`, `py-tree`, `ts-tree`. For example `COMP-NATIVE-DART-TEXT` owns `dartstr`, `module`, `pubspec`, `pytext`, `unicode_tables` (5 sibling files).
3. **Crate root and sub-parts.** `COMP-NATIVE-EVAL` has `packages: []` and owns only the root. Child-limits-parent would turn it into the parent of `eval-rules`. That reverses the flat meaning: the flat parts are peers.
4. **Scan area vs ownership.** FACT: the browser scan roots (`docs/architecture/browser.toml`) are inside `native/report/assets` and mix folders and single files (`archkeel-theme.js`). The core scan root `native` contains them. Two `scan.roots` overlap. `scan.roots` must stay a measuring area (decision A).
5. **Production vs test.** See section 2.
6. **Workspace files.** `native/Cargo.toml` and `native/hatch_build.py` have no owner under rule A unless the root owns them.

## 6. Components that directories alone cannot express (honest list)

- All 61 sub-crate native parts that are file sets in a flat `src/`.
- All 25 shell parts (`archkeel.cli` is one flat folder with 45 files).
- 12 of 15 studio parts and all 5 browser parts (file lists).
- Test code beside production code.
- Anything whose module path comes from `#[path]` or a re-export.

## 7. Examination of the flat parts, and the decision that is left open

Decision 1: directories are the target boundaries; copy no flat component; add no permanent second ownership mechanism. So I examined what the flat parts are before judging them (FACT: `scripts/crate_parts.py`, flat contract `requires`).

| Question | Answer | Count |
|---|---|---|
| Parts inside the 8 multi-part crates | 66 | |
| Of them, required from **another crate** | 17 (crate roots, entry points, and `eval-decide`, `eval-violation`, `model-*`, `report-ruling`, `report-check` by name) | 17 of 66 |
| Of them, used **only inside** their crate | internal structure, not an interface of the crate | 49 of 66 |
| What the outside grants into parts mean | Grants follow the module that **defines** a name, so a consumer of a re-exported type needs a grant to a private part. For Eval: 5 of 14 grants point into `eval-decide` and `eval-violation`. In the target they disappear: a consumer is granted the crate and its interface (INTERFACE-INVENTORY.md). | 5 |
| What the 49 internal parts give today | layering inside a crate: `complete_requires`, `no_component_cycles` at module level, `interface_boundary` between parts | the checks that must **not** be removed |

So: the crate (a directory with `Cargo.toml`) is the real boundary where responsibility and interface meet. The internal parts are structure. A folder can express a part only if its files sit in one folder: 5 of the 66 do (`py-declare`, `py-survey`, `py-unparse`, `py-tree`, `ts-tree`). The other 61 are file sets inside one flat `src/` folder, and a Rust file name does not give its module (`#[path]`).

What a folder cannot express (and I propose no mapping for it): 61 native parts, 25 shell parts, 12 of 15 Studio parts, 5 browser parts, test files beside production code.

| Option | Effect | Cost | Risk |
|---|---|---|---|
| **O1** crate level only | 17 directory components for `native/` | the 49 internal checks above leave the contract | breaks the rule "do not remove existing architecture checks", unless the flat contract keeps them until a replacement exists |
| **O2** move files so a folder is a part | rule A everywhere | many moves and `mod`/`#[path]` rewrites in `native/` | churn; changes production code for a contract reason |

I recommend neither. The owner decides. Until then the flat contract stays productive for the 66 internal parts (AD-3247: the old grammar leaves use only after a proved cutover).

## 8. Rule A run on the real files (valid case and violations)

`evidence/scripts/ownership_example.py` is a reference model (not product code). It uses 21 components: the root, `src/archkeel`, `studio`, 17 crates and `native/report/assets`.

| Check | Result |
|---|---|
| Valid: files inside the scan roots with an owner | 1148 of 1148 (0 unassigned inside the area) |
| Valid: files outside every scan root | 2969 UNASSIGNED (docs 1140, tests 893, fixtures 740, schema 88, tools 63, `.github` 10, `.archkeel` 7, `studio` 7, skills 5, root files 16) |
| Valid: child limits parent | `native/report` owns 92 files, its child `native/report/assets` owns 36. Without the child node, `native/report` owns 128: the 36 files move to the parent. |
| Valid: identity from metadata | Rust 17 of 17 (`Cargo.toml` name, `crates.rs:296`); Python 1 of 1 (`src/archkeel` equals `pyproject.toml` `project.name`) |
| **Violation V1** identity not derivable | `studio`: `studio/package.json` has no `name`. Result: UNKNOWN for the identity, never PASS. 1 of 21. |
| **Violation V2** binding outside the owner | a binding `native.archkeel_core:…` inside the node of `eval` fails semantic check S9 (`examples/minimal/violations/M09-binding-outside-the-owner`) |
| Violation V3 (Core, today) | a symlinked component folder is not seen (`evidence/battery6.out` T5); a symlinked node file is refused `unsafe_path` (T3, T4) |
| Gap G1 (Core, today) | two components with the same `scan.roots` are accepted (T8). `scan.roots` stays a measuring area; no ownership check reads it. |

## 8b. Boundaries that the Eval reference case needs (revision 3)

Decision 4: directories are the boundaries; do not copy the 120 components; take only the boundaries that responsibilities and real communication need; keep the existing checks during migration; no permanent second ownership mechanism.

| Question | Answer | Status |
|---|---|---|
| Which directories does the Core-to-Eval case need? | 7: the root, `native/eval`, `native/core`, `native/report` (provider and its two consumers) and `native/model`, `native/contract`, `native/facts` (owners of the types that Eval's signatures name) | proposed |
| What does real communication need among the 6 crates? | 14 normal Cargo edges: `core` to 5, `eval` to 3, `report` to 4, `model` to 2. Every one has a flat grant (44 of 44 across `native/`; the 4 extra crate-level grants are build-dependencies of the collectors). | verified (`evidence/eval-deps.json`) |
| Does the example carry all 14? | No. It carries 9: `core` to 5, `eval` to 3, `report` to `eval`. The other 5 (`report` to `model`, `contract`, `facts`; `model` to `contract`, `facts`) belong in a real tree, because `complete_requires` forbids a use without a grant. They are omitted to keep the example on this boundary. | stated limit |
| What happens to the internal parts of `eval` (3 parts, 88 `public` names)? | They are not components in the directory contract. No consumer needs them, and they are not an interface of the crate. Their checks stay in the flat contract until a proved cutover. | proposed |
| Is there a mapping from files to parts? | No. I propose none. A part that a folder cannot express stays in the flat contract until the owner decides between O1 and O2 (section 7). | blocked on the owner |
| Is `scan.roots` an ownership? | No. It is the measuring area. The identity prefix comes from `scan.namespace` plus `Cargo.toml` (`native/rust/src/crates.rs:296`); S9 derives it. | implemented (identity), verified (S9 in the model) |

## 9. Not verified

- NOT VERIFIED: how Core would assign a module to a component under rule A. No such code exists (`NODE` parsing sets `packages` and `exact_modules` empty: `native/contract/src/node_parse.rs:50-51`).
- NOT VERIFIED: my regex `mod` walk is approximate (10 production files not reached, e.g. `native/python/src/lib.rs`, `native/dart/src/lib.rs`, `native/facts/src/schema.rs`). The numbers per part may be off by a few files. The total of 599 modules matches the passing self-check.
