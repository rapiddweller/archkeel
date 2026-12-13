# ArchKeel

<p align="center">
  <img src="docs/assets/archkeel-hero.png" alt="ArchKeel: deterministic architecture checks. PASS, FAIL or UNKNOWN." width="100%">
</p>

**See what your code really does. Check it against what you decided.**

Explore a repository in Studio. Follow an import or a call to its source line. Select **Inspect unlinked calls** to see where an invocation was found and why its target is open.
Add an architecture contract to check which components may depend on each other.
Developers can inspect the evidence in the browser, CI reads the exit code, and agents can query the same snapshot.

[![CI](https://github.com/rapiddweller/archkeel/actions/workflows/ci.yml/badge.svg)](https://github.com/rapiddweller/archkeel/actions/workflows/ci.yml)
[![ArchKeel self-check](https://img.shields.io/endpoint?url=https://rapiddweller.github.io/archkeel/self/badge.json&labelColor=141414)](https://rapiddweller.github.io/archkeel/self/index.html)
![no LLM in the verdict](https://img.shields.io/badge/LLM%20in%20the%20verdict-none-e8805d?labelColor=141414)

[![Claude Code plugin](https://img.shields.io/badge/Claude%20Code-plugin-D97757?labelColor=141414)](#claude-code)
[![Codex plugin](https://img.shields.io/badge/Codex-plugin-8A8A8A?labelColor=141414)](#codex)
[![MIT](https://img.shields.io/badge/license-MIT-a8a8ab?labelColor=141414)](https://github.com/rapiddweller/archkeel/blob/main/LICENSE)

**See it live.** Open the [system report](https://rapiddweller.github.io/archkeel/self/index.html)
including the [Rust core](https://rapiddweller.github.io/archkeel/self/core.html) and
[Python shell](https://rapiddweller.github.io/archkeel/self/shell.html),
or [browse the examples](https://rapiddweller.github.io/archkeel/showcase/index.html).
These published reports follow `main`. The Studio pictures below come from this checkout.

<img src="docs/assets/studio-architecture.png" alt="Studio shows ArchKeel’s Python shell, Rust core and TypeScript UI. The arrow from the shell to the core names their declared frame protocol." width="100%">

[Try Studio](#quick-start) · [Check a contract](#check-a-contract) · [Compare CLI performance](#performance) · [Connect an agent](docs/explorer.md#connect-an-agent)

## Why ArchKeel?

| If you are… | Start with a question | Follow the evidence |
| --- | --- | --- |
| A developer | What depends on the module I am changing? | Select the module and follow an incoming import to its file and line. [Studio walkthrough](docs/explorer.md#follow-a-dependency-to-source) |
| An architect | Does this dependency cross an agreed boundary? | Inspect the import and check the declared rule with `archkeel validate`. [Contract guide](docs/onboarding.md) |
| A coding agent | Which source line supports this conclusion? | Query the snapshot over MCP. Follow the relation to its evidence and read the source. [Snapshot queries](docs/explorer.md#query-a-snapshot) |

Read an import or call arrow from source to target. **A imports B** identifies a static
dependency. **A calls B** identifies a call whose target the collector can prove.
**A may call B** links a Python call site to a candidate declaration you can inspect.

ArchKeel checks an architecture contract deterministically, without an LLM in the verdict.
The contract puts checks where the team made decisions. It helps people and agents keep the structure legible.
A false PASS is the worst error: it gives confidence without evidence.

### Doors and windows

A **door** is written structure, such as an import, a published name, a type or a construct.
A rule decides its doors as PASS or FAIL when it has the required inputs.
Import rules check literal targets in import syntax, including TypeScript `import("./store")`
and Dart `deferred as` imports. A runtime loader API such as `importlib.import_module("app.store")`
with a proved fixed target still fails `FIXED-RUNTIME-LOAD`.

A **window** is runtime behavior that the scan cannot bound. For example, `eval(text)` is a
trojan horse: the text can run code that the scan cannot see. Computed imports, reflection
writes, plugins and unseen dispatch can also be windows. Under the
[AD-2260 target](docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md),
each unapproved window is FAIL. The rebuild to this target is in progress.
The built-in rule `WINDOWS-ACCEPTED` lists its site, cause and first action.
A missing input, such as an unreadable file, is neither a door nor a window. It can keep a rule UNKNOWN.

Resolve an open window in one of two ways:

1. Add an approved contract entry. The target result says `CONDITIONAL PASS` and names the premise.
   The entry binds the site and approved content. It survives line shifts but becomes stale when the site changes.
2. Change the code to turn the window into a door.

A `window_patterns` entry covers one operation with a typed witness. The entry records its
author and reviewer roles, the reviewer login, a rationale and a premise ID. Set
`ARCHKEEL_GITHUB_PR` to the PR number and sign in to the GitHub CLI. ArchKeel uses the clean
checkout's GitHub `origin`. Include one line
`ArchKeel-Window: <entry_digest>` per decision in the submitted review.

- **Owner-controlled.** Set `ARCHKEEL_GITHUB_GOVERNANCE=owner` in the trusted scan or MCP server
  environment. The personal repository owner or an active organization owner submits a GitHub
  review with **Comment**. The owner can be the PR author. Branch review protection is optional.
  The latest submitted owner review is the decision for that owner. To withdraw a decision, omit
  its digest from the next submitted review. Submit a new review to change a decision. For an
  organization, the verifier credential needs read access to membership (Members: read for a
  fine-grained token). After a GitHub-attested two-parent merge, ArchKeel uses its second parent
  as the reviewed commit. A one-parent merge can use a review submitted before integration if
  the reviewed commit and integrated commit have the same Git tree. Scan the integration
  commit or a descendant that GitHub can verify. Direct checks of the exact reviewed PR head
  also work. Owner mode can find the PR for its exact integration commit. For a descendant,
  supply the original PR number.
- **Independent.** This is the default. GitHub must report approval for a protected PR, and an
  eligible reviewer other than its author must approve the exact head.

For an open PR, check out its exact head SHA and set `ARCHKEEL_GITHUB_PR`.
Owner mode also accepts GitHub's current `refs/pull/<number>/merge` preview.
GitHub must confirm the preview SHA and its parents: the current base and the reviewed head, in order.
Without a PR number, ArchKeel looks for a unique matching PR through the preview's second parent.
A preview cannot prove a completed merge or authorize later commits.
Run `archkeel validate --json` on a clean, single-part checkout.
Both modes require a GitHub submission time and an unedited review body.
Submit a new review to change the decision. An issue comment does not count.
After integration, verify the same premise ID on the integrated revision.
A changed operation or contract entry needs a fresh decision.

Contract edits through MCP are proposals. Review authorship comes from GitHub. Start the MCP
server with the same environment as native validation and rescan after a review. Missing, stale,
dismissed, or unauthorized reviews leave windows open. A verified approval never overrides a
violation or missing evidence.
Never hide a window to obtain PASS.

## Quick start

From a checkout of this Studio development line, use Python 3.11+, uv and the Rust toolchain:

```sh
make core
uv run archkeel studio .
```

Keep the terminal open. When the repository has a root `.archkeel.json` and no root `archkeel.toml`,
`archkeel studio .` starts in Target mode so you can inspect and author the architecture contract
directly. Pass `--config PATH` to open a Verification scan (or `--discovery --config PATH` for
Discovery). Select **native**, **shell** or **studio** in the browser to explore components and
contracts, or replace `.` with the path to your own Git repository.

For a guided example, choose **Story** and play the MCP map request. Its module lanes follow
the agent’s request from the MCP server into the snapshot query. Pause on a step to inspect its evidence.

<img src="docs/assets/studio-story.png" alt="The final MCP story step, Return the system map, shows the call from explorer_queries.query to explorer_map._map_view and both source locations." width="100%">

## Check a contract

From a project with a commit, run:

```sh
archkeel init                         # draft a contract (Cargo workspace or Python project)
archkeel validate --summary           # check the decisions you put in the contract
archkeel report --output report.json  # write a JSON report (add --format markdown for Markdown)
```

Review the draft responsibilities and rules before using the result in CI. Verification requires a
contract and configuration; `validate` and `report` never draft files. For coding agents, **MCP
(`archkeel-mcp`) is the default interactive workflow** for querying snapshots, inspecting findings,
authoring draft marker-6 contracts (`contract_revision`, `contract_read`, `contract_edit`), and
re-verifying via `rescan()`. Use the CLI (`archkeel`) for installation, initial bootstrap
(`archkeel init`), standalone human runs, scripting, and CI. Pass `--system` to verify all parts of
a contract tree together, or `--target` (`archkeel studio --target` / `archkeel-mcp --target`) to
inspect and author the declared contract tree without collecting source. Edits write draft intent
(`authorized: false`) and never auto-approve observed dependencies. The
[onboarding guide](docs/onboarding.md) walks through a first decision, and
[Connect an agent](docs/explorer.md#connect-an-agent) covers MCP setup, diagnostics, and the
10-step authoring workflow.

| Verdict | Meaning | Default exit |
| --- | --- | --- |
| PASS | Every required rule passes. | 0 |
| CONDITIONAL PASS | Every required rule passes under approved premises. | 0 |
| FAIL | At least one rule has a recorded violation. | 1 |
| UNKNOWN | Evidence is missing for a decision. **UNKNOWN is not a pass.** | 3 |

A refusal also exits 2. The violation baseline is retired in 5.0 ([reference](docs/reference.md#baselines)).

### In CI

```sh
archkeel validate --summary
```

The summary stays within fifteen lines in a CI log. For example, running
`archkeel validate --system --config src/archkeel/archkeel.toml --summary` in this checkout prints
the verdict, rule counts, and top findings or gaps within that budget.

Use `--json` for machine output or `--text` for a human-readable report. By default, a pipe
gets JSON. The Rust core decides the verdict. An LLM can propose a story or explain a result.

## Performance

**27.93 s → 1.18 s** median time to check package ownership on **DATAMIMIC Community Edition**.
The 5.0 development build with the Rust core ran this command **23.7× as fast** as 4.0.1.
Both scanned the same 540 Python files, with 3,169 function and method definitions and 748 class definitions.

<img src="docs/assets/cli-validation-time.png" alt="DATAMIMIC CE median validation time: 27.93 seconds with ArchKeel 4.0.1, 1.18 seconds with the Rust-core development build." width="100%">

Both builds passed the ownership rule. The overall verdict was PASS in 4.0.1 and UNKNOWN in the Rust build, which reported 59 collection gaps.
In a separate scan of the same CE source, Studio linked **3,548 call sites to 1,183 candidate declarations**.
Each link opens the call and its possible target. [Call counts, source examples and reproduction steps](docs/performance.md)

## Install

**Studio and MCP.** Use a checkout containing this guide. To install its CLI outside the
checkout, run:

```sh
make build
uv tool install dist/archkeel-*.whl
archkeel --help
```

For a local MCP client, install the extra in the checkout with `uv sync --extra mcp`.
Use the resulting `archkeel-mcp` executable with the snapshot and repository paths.
See [MCP setup and queries](docs/explorer.md#connect-an-agent).

**Other builds.** The [main build](https://github.com/rapiddweller/archkeel/releases/tag/main-build)
contains a native core. Release [4.0.1](https://github.com/rapiddweller/archkeel/tree/4.0.1/docs)
uses the earlier Python engine. Check `archkeel --help` in the installation you use.
The main build keeps its newest 30 builds. Until 5.0.0 is on PyPI, pin an exact build with the same page:
`uv tool install --prerelease allow --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build "archkeel==<version>"`.
`SHA256SUMS` of the release lists the digest of each kept wheel.

### Claude Code

```sh
archkeel skill install claude
```

### Codex

```sh
archkeel skill install codex
```

Installing a skill writes `SKILL.md` only — it does **not** register or connect the MCP server.
Register your pinned `archkeel-mcp` executable with `--root` and start a new client session so the
tools load (for Codex: `codex mcp add archkeel -- /abs/path/to/archkeel-mcp --root /abs/path/to/repository`).
See [Connect an agent](docs/explorer.md#connect-an-agent) for live, `--system`, `--target`, and
`--snapshot` modes, diagnostic checks (`session_info`), and the 10-step authoring workflow.

## Supported languages

<!-- tiers:start -->
ArchKeel collects source evidence for Rust, TypeScript, Python and Dart.
Rule coverage depends on the language and the available evidence.
Python and Dart support import and interface boundary checks.
Python also checks direct function calls for `call_owner`.
Dart checks cycles when the package map is complete.
Unsupported or unproved cases remain UNKNOWN.
Python and Dart can check named imports against a declared `interface_boundary`.
<!-- tiers:end -->

For coverage by rule, see [known limits](docs/known-limits.md). For contract syntax and examples,
see [rules](docs/rules.md). For development setup and the test gate, see
[Contributing](https://github.com/rapiddweller/archkeel/blob/main/CONTRIBUTING.md).

MIT © 2026 Rapiddweller Asia Co., Ltd. Maintained by [Alexander Kell](https://github.com/ake2l).
