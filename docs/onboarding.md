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

## 2. Check the draft

Inspect the files listed by `init`. The directory-owned `.archkeel.json` nodes form one
[contract tree](../.archkeel.json). A draft alone gives no verdict.
Run `archkeel validate --text` for the configured scan. For a connected system use
`--system`. For example, from the ArchKeel repository root run

```bash
archkeel report --system --config src/engine/archkeel.toml
```

Check the scope, findings and missing evidence before changing any grants.
A measured dependency tells you what the code does. Only the architect can approve it.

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
3. Add only approved dependencies with `add_grant`. Suppose `orders` publishes a bound
   operation `read_total` on its `totals` interface. The consumer can request just that operation.
   The following fragment shows the required `through` selectors in the consumer node.

   ```json
   {"requires": [{"component": "orders", "through": ["totals.read_total"],
                  "rationale": "Billing asks orders for the order total."}]}
   ```

4. Check whether an approved `complete_requires` rule already covers the scope. It closes the
   list of allowed dependencies. See the [root rule](../.archkeel.json) for a working example.
   Keep proposed changes in draft until the architect approves them.
5. Choose additional rule kinds from the [rule catalog](rules.md) (`rule_catalog` in MCP). Give each rule a project-chosen ID and parameters.
6. For each window, approve an eligible contract entry or change the code. Keep all other windows visible.
7. Call `rescan()` in MCP: in `--target` mode, `rescan()` refreshes only the declared target projection
   (it is **not** a source verification scan); in live `--root` mode, `rescan()` runs collection and
   verification and updates `verdict()`, `findings()`, and `unknowns()`.

## 4. Verify the decision

Run `archkeel validate --text` again. Check the [status and exit code](reference.md#exit-codes)
and read any premises behind a conditional pass. Commit the reviewed contract and configuration.
Use `archkeel validate --summary` in CI.

## When the layout cannot be drafted

If project detection is ambiguous, select a project with `archkeel init --root <folder>`.
For a Python or Rust area, use `--area FOLDER`. You can also write the files by hand:

```toml
# archkeel.toml
[scan]
language = "python"
namespace = "shop"           # the name of the package (the crate, the library) you check
roots = ["src/shop"]         # folders below the repository root; no globs
```

Start the contract from the output of `archkeel init` on a project with the same layout, or from the
[contract tree of ArchKeel itself](../.archkeel.json). The
[reference](reference.md) lists each option and [the rules](rules.md) each rule kind.
