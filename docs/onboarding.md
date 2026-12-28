# Onboard a project

Follow this page in a new project that has no `archkeel.toml`. Use the [prebuilt main wheel](../README.md#install) and a Git repository with a commit.
Check the installed version with `archkeel --version`.

## 0. Inspect before drafting (optional)

Start with one component. What does it own? Which services does it offer? Who needs them?
The [shipbuilding example](architecture/boundaries-interfaces-evidence.md) shows which details belong in the plan.

Run `archkeel studio` at the project root. With no contract, Studio opens Discovery.
Write the contract, then select **Rescan**: the same session verifies it.
The core reads the project manifests. For example, a TypeScript project can start with
`tsconfig.json` alone. Studio writes neither an ArchKeel configuration nor a contract.

If the core cannot identify a single project, select a project root or supply a
[scan configuration](reference.md#configuration). An existing `archkeel.toml` takes
precedence over detection. An explicit missing or invalid configuration stops the scan.

To restrict a TypeScript scan to production code, you can add `archkeel.toml`.
This optional example assumes that
`tsconfig.json` is at the root and production code is under `src`. Adjust the paths and namespace
to match your project.

```toml
[scan]
language = "typescript"
roots = ["src"]
namespace = "plugin"
tsconfig = "tsconfig.json"
```

Run `archkeel studio --discovery` from that root. For verification, write and review a
contract separately. See the [TypeScript example](../fixtures/H-typescript/.archkeel.json).
With a single detected TypeScript project, `archkeel init` can draft components from the measured folders. Review those components and add the boundaries you want to check.

For a configuration in another directory, use its path.

```bash
archkeel studio --discovery --config path/to/archkeel.toml
```

Discovery shows observed source and groups from the folder layout.
It does not write a Contract or give an architecture verdict. A layout group is not an approved component.
Check the coverage information. An unresolved call or unsupported fact is not proof of absence.
Open a group or an edge to inspect the source evidence. See [Explorer](explorer.md).

## 1. Draft the files with `init`

```bash
cd /path/to/project
archkeel init
```

`init` lists the files it drafts. It does not replace existing files or run Verification.
Use `--json` for JSON output.
`validate` and `report` require a Contract and a scan scope that the core can resolve.
If a required input is missing, they refuse without a verdict and do not draft files.

For these layouts, `init` reads the folders and manifests, not the code:

| Layout | One component for each |
|---|---|
| Python, one top-level package (`src/shop` or `shop`) | subpackage directory |
| Python, several top-level packages | top-level package directory |
| Cargo workspace (`[workspace] members`) | crate directory |

Modules beside the subpackages in a single Python package (such as `__init__.py`) are owned by the
root `.archkeel.json` node.

For Python, a source directory can contain several importable packages. The draft reads
the setuptools `package-dir` mapping, `packages` list, and `packages.find` (`where`, `include`,
`exclude`, `namespaces`) in `pyproject.toml`, as well as an existing Python `[scan]` table in
`archkeel.toml` when present.
In a scan with `namespace = ""`, a module name starts below an import root. For example,
`lib/shop/orders.py` under the root `lib` has the name `shop.orders`.
A Python project with several regular packages next to its manifest uses their parent
as the import root. If the same packages sit under another directory, the draft checks
the packaging metadata. Competing import roots leave affected targets unresolved. A pytest search path
alone does not establish the import path of the application.

The first verdict is still `UNKNOWN`, because each responsibility is a `TODO`. A name that the
layout does not have refuses the draft and writes nothing.

`archkeel init` drafts through the Core's one writer (`init_contract`, then `add_component` for each
directory; no `decided_by` and no `requires`). It reads the components of a Cargo workspace and of a
Python project from the manifests. For each other project (TypeScript, Java, Kotlin, Dart, one Rust
crate) it runs a Discovery scan. The folders that divide the measured files become the components.
Test files do not count. Files above these folders stay in the root node. This
measured draft lists the folders with source files that its verdict does not read, with the reason. A
draft from manifests did not check them: `init` says so, and `init --json` gives `left_out: null`.

An open session always drafts from the measured folders. In MCP, call `contract_draft` to read the plan. Pass its
`snapshot` as `confirm_snapshot` to write it, then call `rescan`. When the project changed after the
plan, nothing is written: scan again and read the new plan. In Studio, open **Draft a contract**
beside the reason for the missing verdict, then select **Write the draft and rescan**.

After adopting the skeleton and running `archkeel studio`, run
`archkeel init --from-snapshot <SNAPSHOT> --out <FOLDER>` to write `.archkeel.draft.json` with
proposed grants, proven operations, and gaps.

`init` checks the Rust store identity for the whole repository. It refuses changes to tracked
or unignored files, including files outside the scan roots. The message gives the number of
changed paths and the first path in sort order. Run Studio again to refresh the snapshot.
Git-ignored untracked files and the root file `.archkeel.draft.json` do not affect this check.
A file with the same name in a subdirectory counts as a repository input.

### A mixed repository: a system

If the repository has several language areas (a Python backend and a Dart app; a Python platform
and two TypeScript apps; a Cargo workspace), the draft is a **system** (AD-660): the file
`docs/architecture/architecture-system.json` with one part for each area, and for each part its own
`archkeel.toml`, contract and page in `docs/architecture/<part>/`. `validate` and `report` take that
document when there is no `archkeel.toml`; `archkeel report --output report.md --format markdown`
writes a Markdown guide of the components, requirements, and layer orders (or open `archkeel studio`
to inspect the system). If you have an `archkeel.toml`, it wins: run
`archkeel report --config docs/architecture/architecture-system.json`.

Each part states what it is responsible for, what it is not, and what it gives (all `TODO` first).
An interface between two parts needs a schema file (OpenAPI, proto, ...): the draft names one only
where such a file lies inside a part, and each other part is an open candidate caller. Add the
others to `interfaces` of the system document by hand. The contract has two rules: every module
has one owner, and no component cycle. A Python project must declare `requires-python` in
`pyproject.toml`; if not, the output says so, because the core cannot decide the scan scope.

## 2. Read the first verdict

Review the draft and run `archkeel validate --text`.
Open decisions usually give `UNKNOWN`. A proved violation still gives `FAIL`.
The result lists decisions that need your input:

```text
validate: UNKNOWN -> exit 3 (0 of 2 rules cannot be decided)
Parts that are not decided (8):
  4 x a component without a written responsibility
      architecture-contract.json/components/0/responsibilities billing: The architect-decided component has no substantive responsibility.
  2 x a rationale that is still a placeholder
      architecture-contract.json/rules/0/rationale ASSIGNMENT-COMPLETE: The rationale is a placeholder.
  1 x graph drift
      ... found and not drawn: billing->orders, orders->catalog.
```

`graph drift` shows the imports between your components that the code has today.
Read the built-in `WINDOWS-ACCEPTED` row too. Under the AD-2260 target, an unapproved window
is FAIL. The rebuild to this target is in progress.
See [doors and windows](../README.md#doors-and-windows) for the two ways to close a window.

## 3. Decide (MCP-first for coding agents)

For coding agents, **MCP (`archkeel mcp`) is the default interactive authoring workflow** once
`archkeel init` has drafted `.archkeel.json`. Use `session_info`, `contract_read`,
`contract_revision`, `contract_edit`, and `rescan` over MCP instead of hand-editing `.archkeel.json`
files or falling back silently to CLI contract commands. See the
[10-step MCP authoring & verification workflow](explorer.md#connect-an-agent) for Codex registration,
diagnostic recovery, and the full edit cycle.

Every `contract_edit` call writes **DRAFT intent** (`authorized: false`) through the Core's one
Contract Writer and never auto-approves observed dependencies. Authorization happens in protected Git
review. For non-MCP shell scripts, `archkeel contract revision` and `archkeel contract edit` send
the same typed operations (`add_responsibility`, `add_grant`, `add_rule`, `set_layer`, etc.).

Use `set_interface_members` to replace the `uses` of a provider interface. The Writer keeps its
operations. A nonempty `uses` list creates the interface with `operations: []` if the id is new.
An empty list clears `uses` on an existing interface only if the resulting contract is valid.

```json
{"op":"set_interface_members","component":"orders","interface":"identifiers","uses":[{"type":"OrderId","members":["as_str"]}]}
```

1. Replace each `TODO` in `responsibilities` (`add_responsibility` / `remove_responsibility`) with
   one sentence: what the component owns.
2. Replace each `TODO` in a rule `rationale` (`set_rule`) with the reason for the rule.
3. For each dependency that the architect approves, add a grant (`add_grant`) to the component. A
   dependency that you do not want is not listed, and code that has it fails:

   ```json
   "requires": [{"component": "orders", "rationale": "Billing asks orders for the order total."}]
   ```

4. Add the rule that closes the list (`add_rule`). Without it, unlisted dependencies stay undecided:

   ```json
   {"id": "REQUIRES-COMPLETE", "kind": "complete_requires",
    "rationale": "Only the listed dependencies are allowed.",
    "provenance": ["docs/architecture/architecture.md"], "decided_by": "architect"}
   ```

5. Choose additional rule kinds from the [rule catalog](rules.md) (`rule_catalog` in MCP). Give each rule a project-chosen ID and parameters.
6. For each window, approve an eligible contract entry or change the code. Keep all other windows visible.
7. Call `rescan()` in MCP: in `--target` mode, `rescan()` refreshes only the declared target projection
   (it is **not** a source verification scan); in live `--root` mode, `rescan()` runs collection and
   verification and updates `verdict()`, `findings()`, and `unknowns()`.

Edit the graph in `docs/architecture/architecture.md` of your project to draw the same dependencies:

````markdown
<!-- archkeel-component-graph -->
```mermaid
graph TD
    billing --> orders
    orders --> catalog
    root
```
````

## 4. Get PASS or FAIL

```bash
archkeel validate --text
```

- **PASS** (exit 0): every rule holds with the required evidence without an approved window premise.
- **CONDITIONAL PASS**: the result depends on an approved premise. Read the premise before relying on it.
- **FAIL** (exit 1): the code breaks a decision or has an unapproved window. Fix the code, or change
  the decision on purpose.
- **UNKNOWN** (exit 3): the core cannot decide a rule. Read the line; UNKNOWN is not a pass.

Commit the contract and configuration files. Run `archkeel validate --summary` in CI;
`archkeel report --output report.md --format markdown` writes a Markdown report.

The planned final 5.0 release gate also requires decided doors and closed windows in two pinned
frames. See the [AD-991 amendment](architecture/decisions/ad-991-final-5-0-requires-the-complete-system-frame.md#amendment-2026-11-29-two-frames-doors-and-windows-owner-decision-d3).
That amendment takes effect when the new release gate lands; it is not the current gate.

## When the layout cannot be drafted

If project detection is ambiguous, select a project with `archkeel init --root <folder>`.
For a Python or Rust area, use `--area FOLDER`. You can also write the files by hand:

```toml
# archkeel.toml
[scan]
language = "python"          # or "rust", "typescript", "dart"
namespace = "shop"           # the name of the package (the crate, the library) you check
roots = ["src/shop"]         # folders below the repository root; no globs
```

Start the contract from the output of `archkeel init` on a plant, or from the
[contract tree of ArchKeel itself](../.archkeel.json). The
[reference](reference.md) lists each option and [the rules](rules.md) each rule kind.
