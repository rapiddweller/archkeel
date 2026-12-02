# Onboard a project

Follow this page in a new project that has no `archkeel.toml`. It takes five minutes and ends in
a verdict. You need the native-core development build installed (`archkeel --version`) and a Git repository with a commit.

## 0. Inspect before drafting

```bash
archkeel studio .
```

Without a contract configuration, Studio shows observed source and groups from the folder layout.
It does not write a contract or give a policy verdict. A layout group is not an approved component.
Check the coverage information. An unresolved call or unsupported fact is not proof of absence.
Open a group or an edge to inspect the source evidence. See [Explorer](explorer.md).

## 1. Run `validate`: the files are drafted for you

```bash
cd /path/to/project
archkeel validate
```

Without `archkeel.toml`, `validate` (and `report`) first drafts the files, as `archkeel init`
does, and says so in one block before the verdict:

```text
ArchKeel created archkeel.toml and a first contract draft with 4 components from your package layout.
Why: there was no archkeel.toml. Written: archkeel.toml, architecture-contract.json, docs/architecture/architecture.md. No file was replaced.
Review the open decisions listed below, then run archkeel validate again. Guide: .../docs/onboarding.md
```

No existing file is replaced. If you want nothing written (CI, a read-only checkout), use
`archkeel validate --no-init` or set `ARCHKEEL_NO_INIT=1`: the run writes nothing and tells you what
the layout would give. `archkeel init` drafts the files without a run and prints text (`--json` for
JSON).

The draft reads the folder layout, not the code:

| Layout | One component for each |
|---|---|
| Python, one top-level package (`src/shop` or `shop`) | subpackage |
| Python, several top-level packages | top-level package |
| Cargo workspace (`[workspace] members`) | crate |
| `package.json` with `workspaces` | workspace package |

Modules beside the packages go in a separate component, usually named `root`.

For Python, a source directory can contain several importable packages. The draft reads
the common setuptools `package-dir` mapping and `packages.find.where` in `pyproject.toml`.
In a scan with `namespace = ""`, a module name starts below an import root. For example,
`lib/shop/orders.py` under the root `lib` has the name `shop.orders`.
A Python project with several regular packages next to its manifest uses their parent
as the import root. If the same packages sit under another directory, the draft checks
the packaging metadata. Competing import roots leave affected targets unresolved. A pytest search path
alone does not establish the import path of the application.

### Start from a layered or hexagonal shape

If you know the shape that you want, add `--preset` to `archkeel init`. You name the components;
the preset never guesses a name. The names are components of the draft: the folders in the table
above. `--layers` lists them from the outermost layer to the innermost one. The preset works on a
draft of one language area. It adds `layer` to the named components and rules of existing kinds.
Each rule has a rationale of one sentence. Without `--preset` the draft is the same as before.

A layered example. `cli` is the outermost layer and `model` is the innermost one. An inner layer
must not import an outer layer:

```bash
archkeel init --preset layered --layers cli,render,app,store,model
```

The draft has one `forbidden_dependency` rule for each pair of an inner and an outer layer (here
10). Their targets are checked against imports. It also has one `layer_order` rule. That rule
checks the `requires` that you add later: a requirement must point from an outer layer to an inner
one.

A hexagonal example. `--layers` lists the core (`app` outside, `model` inside), and `--adapters`
lists two or more adapters. The core must not import an adapter, and adapters must not import each
other:

```bash
archkeel init --preset hexagonal --layers app,model --adapters store,render
```

The draft has the same rules for the core and its adapters, one `sibling_isolation` rule for the
adapters, and one `layer_order` rule. The adapters form the outermost layer, named `adapters`.

The first verdict is still `UNKNOWN`, because each responsibility is a `TODO`. A name that the
layout does not have, a repeated name, or a count that does not fit the preset refuses the draft
and writes nothing.

### A mixed repository: a system

If the repository has several language areas (a Python backend and a Dart app; a Python platform
and two TypeScript apps; a Cargo workspace), the draft is a **system** (AD-660): the file
`docs/architecture/architecture-system.json` with one part for each area, and for each part its own
`archkeel.toml`, contract and page in `docs/architecture/<part>/`. `validate` and `report` take that
document when there is no `archkeel.toml`; `archkeel report --output report.html` then draws the
system: one box for each part with its language, and the components inside it. If you have an
`archkeel.toml`, it wins: run `archkeel report --config docs/architecture/architecture-system.json`.

Each part states what it is responsible for, what it is not, and what it gives (all `TODO` first).
An interface between two parts needs a schema file (OpenAPI, proto, ...): the draft names one only
where such a file lies inside a part, and each other part is an open candidate caller. Add the
others to `interfaces` of the system document by hand. The contract has two rules: every module
has one owner, and no component cycle. A Python project must declare `requires-python` in
`pyproject.toml`; if not, the output says so, because the core cannot decide the scan scope.

## 2. Read the first verdict

The first verdict is usually `UNKNOWN`: the draft leaves decisions open. If a rule finds a
violation, the verdict is `FAIL` instead. For a component cycle, the run says: "This is a real cycle
in your code that the drafted rule 'no component cycles' catches; keep it as a finding, or change the
rule in the contract." The list is your work:

```text
validate: UNKNOWN -> exit 2 (0 of 2 rules cannot be decided)
Parts that are not decided (8):
  4 x a component without a written responsibility
      architecture-contract.json/components/0/responsibilities billing: The architect-decided component has no substantive responsibility.
  2 x a rationale that is still a placeholder
      architecture-contract.json/rules/0/rationale ASSIGNMENT-COMPLETE: The rationale is a placeholder.
  1 x an open decision in the contract (a TODO)
      architecture-contract.json/rules 12 open dependency decisions: Component dependency directions remain undecided.
  1 x graph drift
      ... found and not drawn: billing->orders, orders->catalog.
```

`graph drift` shows the imports between your components that the code has today.
Read the built-in `WINDOWS-ACCEPTED` row too. Under the AD-2260 target, an unapproved window
is FAIL. The rebuild to this target is in progress.
See [doors and windows](../README.md#doors-and-windows) for the two ways to close a window.

## 3. Decide

Edit `architecture-contract.json`:

1. Replace each `TODO` in `responsibilities` with one sentence: what the component owns.
2. Replace each `TODO` in a rule `rationale` with the reason for the rule.
3. For each dependency that you want, add `requires` to the component. A dependency that you do
   not want is not listed, and the code that has it fails:

   ```json
   "requires": [{"component": "orders", "rationale": "Billing asks orders for the order total."}]
   ```

4. Add the rule that closes the list. Without it the other dependencies stay undecided:

   ```json
   {"id": "REQUIRES-COMPLETE", "kind": "complete_requires",
    "rationale": "Only the listed dependencies are allowed.",
    "provenance": ["docs/architecture/architecture.md"], "decided_by": "architect"}
   ```

5. Choose additional rule kinds from the [rule catalog](rules.md). Give each rule a project-chosen ID and parameters.
6. For each window, approve an eligible contract entry or change the code. Keep all other windows visible.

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
- **UNKNOWN** (exit 2): the core cannot decide a rule. Read the line; UNKNOWN is not a pass.

Commit the three files. Run `archkeel validate` in CI; `archkeel report --output report.html` writes
one page for people.

The planned final 5.0 release gate also requires decided doors and closed windows in two pinned
frames. See the [AD-991 amendment](architecture/decisions/ad-991-final-5-0-requires-the-complete-system-frame.md#amendment-2026-11-29-two-frames-doors-and-windows-owner-decision-d3).
That amendment takes effect when the new release gate lands; it is not the current gate.

## When the layout cannot be drafted

The draft refuses (exit 2, nothing written) a project with no top-level Python package, a
TypeScript project without `workspaces`, a single Cargo crate, a Dart project, and a root with both
a Cargo and a package.json workspace. Run `archkeel init --root <folder>` for one part, or write the
files by hand:

```toml
# archkeel.toml
[scan]
language = "python"          # or "rust", "typescript", "dart"
namespace = "shop"           # the name of the package (the crate, the library) you check
roots = ["src/shop"]         # folders below the repository root; no globs
contract = "architecture-contract.json"
```

Start the contract from the output of `archkeel init` on a plant, or from the
[contract of ArchKeel itself](architecture/target/shell-contract.json). The
[reference](reference.md) lists each option and [the rules](rules.md) each rule kind.
