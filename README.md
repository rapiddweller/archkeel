<h1><img src="docs/assets/archkeel-mark.svg" alt="" height="28" align="absmiddle"> ArchKeel</h1>

**Build software that holds together.**

**Measure deeply. Govern structurally.** Your architecture contract names owners, boundaries
and interfaces. ArchKeel checks the implementation against that plan. It shows which line crosses
a boundary, which permission is missing and where the evidence stops.

<a href="https://archkeel.com/studio/"><img src="docs/assets/archkeel-vessel.webp" alt="A cutaway of a container ship shows orange dependency paths connecting containers on deck to software modules inside the hull." width="100%"></a>

Follow one connection from the
[ship’s plan to the code](docs/architecture/boundaries-interfaces-evidence.md).

**[Open the live Studio demo](https://archkeel.com/studio/)** · [Quick start](#quick-start) · [Connect an agent](#archkeel-mcp-for-coding-agents) · [Contract rules](docs/rules.md) · [Migrate from 4.x](docs/migration-4-to-5.md)

## Install

Install the prebuilt wheel of `main`. It carries the core binary and the MCP extra:

```sh
uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]>=5.0.0.dev0'
archkeel --version
```

Without uv, run `python -m pip install --only-binary=archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]>=5.0.0.dev0'`.
Do not build the core to get the CLI. The wheel exists for macOS x86_64 and arm64, manylinux
x86_64 and aarch64, musllinux x86_64 and win_amd64.

## Quick start

Install ArchKeel as above, then run `archkeel studio` at the root of your project. To try ArchKeel on its own
source, see "Develop ArchKeel" below.

## Develop ArchKeel

Use a Git checkout of `main`, Python 3.11+,
[uv](https://docs.astral.sh/uv/), Make, Rust with Cargo, Node.js and npm.
Node.js builds the Studio UI. The installed analyzer does not need it.

```bash
make core
make studio-ui-generate
uv sync --locked --extra mcp
source .venv/bin/activate
archkeel studio --system --config src/archkeel/archkeel.toml
```

Keep the terminal open. In **Explore**, select **Atlas → Currents**.
Select `workspace` on the ring to inspect its inbound and outbound imports.

Stop Studio with Ctrl+C. Run the same system check in the terminal:

```sh
archkeel validate --system --config src/archkeel/archkeel.toml --summary
```

`--config` selects one part. `--system` includes the other parts of the contract tree.
At commit `a25b4ef24`, this check returned `FAIL` with 248 violations. Exit code 1 means the check found violations.

### Check your own repository

For a first look, run `archkeel studio` at the project root. With no contract, Studio
opens Discovery. A single supported project with an unambiguous manifest needs no
`archkeel.toml`. Add one to customize the scope. Discovery gives no verdict.

In a Python project or Cargo workspace, use `archkeel init` to draft a configuration and contract.
Review the responsibilities and allowed dependencies before you use the contract in CI.
See the [onboarding guide](docs/onboarding.md) for a first decision.

From a project root with `archkeel.toml` and a contract, run `archkeel studio` to inspect the project
or `archkeel validate` to check it. Use `archkeel validate --summary` for a short CI log.
To build a platform wheel from a checkout, run `make build` in the ArchKeel repository.
The wheel in `dist/` includes the native core and Studio.

## How ArchKeel verifies architecture

An architecture contract states which component owns each module, what it publishes and who may use it.
Permission to use a component does not grant access to its internals.

### Boundaries, interfaces and evidence

The provider publishes a named interface. A consumer selects it in `requires.through`.
Select `interface.operation` to limit the dependency to one operation. Passing a value
does not grant access to its fields. A private refactoring that preserves the interface
and all other commitments needs no contract change.

Use the same evidence for three questions:

- **Enforcement:** Does the dependency cross a boundary without permission?
- **Architecture intelligence:** Which consumers depend on this interface?
- **Engineering quality:** Which implementation choices deserve inspection?

New contracts created with `init_contract` use `contract_mode: structural`. The five automatic
Python construct checks produce observations with coverage. Explicit rules remain binding.
Existing contracts without a mode keep their previous checks.

### Reading the evidence

| What the scan finds | Example | What to check |
| --- | --- | --- |
| **Door** — a written dependency | `from store import save` | May this component import `save` from `store`? |
| **Window** — a runtime choice the scan cannot bound | A plugin loader takes a name from user input. | Can you make the target explicit, or does this site need approval? |
| **Evidence gap** | The scan cannot read a required file. | Restore coverage before you rely on the result. |

An unapproved window fails `WINDOWS-ACCEPTED`. Replace the runtime choice with a written dependency
or obtain approval for the specific operation. A verified approval names the premise the result depends on.
It cannot cancel another violation or fill an evidence gap.

<details>
<summary>How to review a window on GitHub</summary>

1. Add a `window_patterns` entry for one operation or [one complete class of receiver writes](docs/rules.md#window-patterns).
   Record the witnesses, rationale, premise ID, author and reviewer roles, and reviewer login.
2. Check out the exact pull request head. Use a clean worktree with a GitHub `origin`.
3. Sign in to the GitHub CLI. Set `ARCHKEEL_GITHUB_PR` to the pull request number.
4. Include one `ArchKeel-Window: <entry_digest>` line per decision in the submitted review.
5. Run `archkeel validate --json` and check the premise ID. Check it again after integration.

**Independent review** is the default. GitHub must report approval for a protected pull request.
An eligible reviewer other than the author must approve the exact head.

**Owner review** applies to a single part. Set `ARCHKEEL_GITHUB_GOVERNANCE=owner` in the trusted
scan or MCP environment. The repository owner or an active organization owner submits a **Comment** review.
The owner can be the author. Organization membership requires read access.
The latest submitted owner review replaces that owner's earlier decision.

Submit a new review instead of editing the old one. An issue comment does not count.
A changed operation or contract entry needs a fresh decision.
Use the same environment for MCP and run `rescan` after review.

</details>

See the [contract rules](docs/rules.md) and the [doors and windows decision](docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md).

### What do the four verdicts mean?

Only `eval` in the native Rust core decides the verdict. The CLI, Studio and coding agents report it.
When rules disagree, the first applicable row wins.

| Verdict | Meaning | CLI exit |
| --- | --- | ---: |
| `FAIL` | At least one rule has a proven violation. | 1 |
| `UNKNOWN` | Evidence or coverage is missing for at least one decision. | 3 |
| `CONDITIONAL PASS` | All rules pass, but at least one depends on an approved premise. | 0 |
| `PASS` | All rules pass in the checked scope without an approved premise. | 0 |

Exit code 2 means the command could not complete or deliver its result.
Use `archkeel validate --json` to distinguish the two verdicts that exit with 0.

## ArchKeel Studio

<a href="https://archkeel.com/studio/"><img src="docs/assets/atlas-saleor-strata.png" alt="ArchKeel Atlas shows imports across Saleor’s API, Platform, Integrations and Commerce layers." width="100%"></a>

[Explore Saleor in Studio](https://archkeel.com/studio/) · Rotate the four layers in **Strata** or [inspect imports in **Currents**](https://archkeel.com/studio/#currents). The demo uses a read-only snapshot with partial coverage.

Studio reads a local SQLite snapshot for source evidence and verification results.
**Design** reads the live contract so you can review changes before the next scan.

| View | Question it answers |
| --- | --- |
| **Explore** | Which components depend on this one? Select a relation to inspect its evidence. |
| **Explore → Review** | Start with hotspots by file, module, API or directed pair. Check Q01–Q24, compare definitions and inspect the evidence. |
| **Design** | Which interfaces and dependencies does the contract allow? |
| **Scenarios** | Which steps in a proposed call path have source evidence? |
| **Atlas → Import Currents** | Which components send or receive the most imports? |
| **Atlas → Code Skyline** | Which large files have runtime windows or evidence gaps? |
| **Atlas → Code Fingerprint** | How are modules, windows and gaps distributed across owners? |
| **Atlas → Architectural Strata** | Which imports connect decks? Drag to orbit, scroll to zoom and select a module to inspect it. |

### Play a scenario and inspect the evidence

In **Scenarios**, open **archkeel report — Write an HTML report** (`report-html.story.json`).
Select **Play story**, or select **Full path** and go to step 6 with **Evidence** open.

<img src="docs/assets/studio-story.png" alt="Studio resolves the Python call to exchange at step 5. Step 6 is Unknown because the snapshot does not record the subprocess boundary to Rust main." width="100%">

The Python call to `exchange` resolves. The snapshot also contains the definition of Rust `main`.
That does not prove that the Python process started it. Studio marks the transition **Unknown**
and shows the author's explanation separately.

## ArchKeel MCP for coding agents

Use the Model Context Protocol (MCP) to give an agent access to the code index and contract.
After the quick start, configure your client to run this command over standard input and output
from the checkout root:

```sh
archkeel-mcp --root . --system --config src/archkeel/archkeel.toml
```

Point the client at `.venv/bin/archkeel-mcp` if it does not use the active environment.
Call `session_info` to check the repository, session mode and available tools.
[Wait for the first snapshot](docs/explorer.md#wait-for-the-first-snapshot) before querying.

For code queries without a contract, run `archkeel-mcp --root . --code`.
A pinned Studio snapshot supports `search` and `source`, but not `code_search` or `call_paths`.
Check `session_info().available_tools` before you choose a query.

| Ask the agent | MCP tools |
| --- | --- |
| Where is this function defined? | `code_search` finds indexed symbols. `search_code` finds text in project files. |
| Who calls it? | Pass the definition ID and snapshot from `code_search` to `call_paths`. If calls are unlinked, use `code_search(text="name", scope="calls")` to inspect written calls. A name match does not prove the target. |
| Which callers and tests does this change affect? | `change_impact` compares static paths on both sides of a Git change. |
| Did the index include this directory? | `check_index_coverage` reports exclusions and missing evidence. |
| Where should I start a review? | Call `engineering_review` with `view="findings"` or `view="catalog"`. [Reuse the Studio snapshot](docs/explorer.md#review-an-engineering-principle) to reproduce a selection. |
| Does the contract permit this dependency? | Use `contract_read`, then inspect `relationship_review` and `findings`. |

**Live Studio sync:** Open **Design** on the same worktree and enable automatic refresh.
An agent can use `contract_edit` with the current revision to write a draft. It cannot authorize the change.
Review the edits in Studio. Call `rescan` in the live MCP session to verify the new revision.

See [MCP setup](docs/explorer.md#connect-an-agent) and [compiler requirements](docs/explorer.md#compiler-requirements).

## FAQ

### How is ArchKeel different from linters or graph RAG tools?

A linter can flag a code pattern. Graph-based retrieval (Graph RAG) can find related code for a model.
ArchKeel checks whether a dependency is allowed by a specific contract and returns a verdict for CI.
An agent can explain the evidence. No language model decides the verdict.

### What languages are supported?

<!-- tiers:start -->
ArchKeel collects source evidence for Rust, TypeScript, Python and Dart.
Rule coverage depends on the language and the available evidence.
Python and Dart support import and interface boundary checks.
Python also checks direct function calls for `call_owner`.
Dart checks cycles when the package map is complete.
Unsupported or unproved cases remain UNKNOWN.
Python and Dart can check named imports against a declared `interface_boundary`.
<!-- tiers:end -->

The [Rust engine](docs/architecture/native.md) collects evidence for all four languages.
Admission validates each collector reply before Model uses its facts. See [known limits](docs/known-limits.md).

### What does UNKNOWN mean?

ArchKeel lacks evidence for a decision. For example, an empty caller list cannot establish that
there are no callers if the index excluded a package. Check coverage and any remaining result pages.

### Does TypeScript analysis need Node.js?

No. ArchKeel embeds a TypeScript compiler written in Rust. Analysis needs neither Node.js nor a local
TypeScript installation. Supply a valid `tsconfig.json`. Missing project dependencies can leave calls unresolved.

[CLI reference](docs/reference.md) · [Studio walkthrough](docs/explorer.md) · [Contributing](https://github.com/rapiddweller/archkeel/blob/main/CONTRIBUTING.md)

[MIT](https://github.com/rapiddweller/archkeel/blob/main/LICENSE) © 2026 Rapiddweller Asia Co., Ltd. Maintained by [Alexander Kell](https://github.com/ake2l).
