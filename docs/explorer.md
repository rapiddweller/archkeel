# Local architecture Explorer

Install ArchKeel with the prebuilt wheel (see the [README](../README.md#install)):
`uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]>=5.0.0.dev0'`.
Open a repository with `archkeel studio /path/to/repository`. In a source checkout of ArchKeel,
run `make core` first and use `uv run archkeel studio /path/to/repository`.
Existing scripts can use `explore` as an alias.
Omit the path to use the current repository, or use `--root PATH`. Do not combine both forms.
Without a contract, the Explorer shows observed source and package groups. It does not write a
contract. A project-specific schema file or a gap-free scan is not required to open it. UNKNOWN and partial
coverage remain visible; they do not become a PASS.

Interactive Studio opens before the first source scan finishes. It shows
the current step and elapsed time, then opens the workspace automatically.
If the scan fails, correct the cause and select **Retry**. A new `--json`
session waits for publication so scripts can use the snapshot path immediately.

Concurrent starts with the same root, mode and configuration share one Studio.
If the first process has no confirmed URL after about five seconds, retry later.
An explicit `--port` starts a separate server.

Use `uv run archkeel studio --system` in a checkout with a connected system.
Open **Explore** and choose a component. If a scope contains both components and
files, use **Subcomponents** or **Modules** to switch between them. The breadcrumb
returns to the enclosing scope. **Browse** opens the keyboard-accessible tree.
Drag the inner edge of **Browse** or **Inspector** to change its width.
You can also focus the divider and use the left and right arrow keys.
Use Home and End for the limits. Double-click the divider or press Enter
to restore the default width. The width lasts until you reload Studio.

**Diagram** opens first for modules. The map shows imports when available,
then calls. In large scopes, choose a file or directory in **Find file** to
focus its connections. Arrows beside the count page through those connections.
Local links appear before links outside the scope. Choose **None** to see
a section of the selected folder without links. **Cards** lists all files
on the loaded page, including files with no connections.

In a large Discovery system, **Diagram** samples linked modules in each observed
part. The counters show how much of the loaded graph you see. Open a card for
its neighbourhood. A part is not a component. An isolated card does not prove
that the module has no dependencies.

Discovery hides test paths by default. Select **Show tests** to include them
in the map, search, module inventory, coupling ranking, Atlas and matrix.
The filter uses directory and file names. Inline tests can remain.
Component totals from the scan can include test paths. The filter only
changes counts that Explorer can compute from individual module records.
The snapshot, per-file measurements and verification results stay unchanged.

**Review → Matrix** shows observed module groups when there is no contract.
Read from a consumer row to a provider column. Select a count to see the
module pairs and inspect either endpoint. One statement can produce many
import records. A blank cell does not establish that a dependency is absent.
**API surface** shows declarations. Use **Findings** in a verified snapshot
for violations. **Copy MCP request** copies a tool call for a connected agent.

Without component owners, **Atlas → Currents** shows recorded local import
records. Follow a card from importer to imported module. The inspector lists
all recorded neighbours, including any import within the same module.
**Skyline** and **Strata** use distinct import targets on a square-root scale
when no physical line counts exist. Targets can include external dependencies.
They do not count import sites. Check the unit and the lower-bound mark `≥`.

For the default overview, use MCP `map(view="hierarchy", hide_tests=True)`.
For the flat inventory, page `map(parent="system", view="components", hide_tests=True)`
until `next_cursor` is null. Compare `import_targets` on modules. For Currents,
use `import_site` edges with `resolution="local"` and two module endpoints.
Use `relations(aggregate=...)`, `evidence(relation=...)` and `source(reference=...)`
to check the recorded location. A same-module pair has no line between cards.

A layer frame follows the contract. A directory frame follows the recorded path.
Language marks summarize the recorded modules, including those in child components.

Use **Search** or MCP `search(text="Python", parent="system")` to find modules.
Search matches a full language name or part of a name or path, ignoring case.
For a language inventory, check `item.language` and follow every `next_cursor`.
For a quick summary, read `overview().coverage.parts` and `coverage.gaps` first.
`files_indexed` counts distinct module paths. A library can include several physical files.

### Review an engineering principle

Open **Explore → Review → Hotspots**. Start with one measure.

| View | What is ranked | MCP view |
| --- | --- | --- |
| Findings | Files by published findings. Each finding counts once per affected file. Counts across files can overlap. | `findings` |
| Coupling | Modules by distinct import targets. ≥ marks a lower bound. | `coupling` |
| API surface | Components by declared interface count. Check callers before narrowing the API. | `surface` |
| Dependencies | Directed pairs by cross-component imports. The Matrix shows internal imports in grey. G marks a declared grant even without an import count. | `dependencies` |

The last three measures guide inspection. Only Eval decides violations. Discovery
starts with Coupling. Missing measurements and findings without a location
appear separately. The example on the right represents one finding in a file.
**Review rule** opens all groups for that rule across the snapshot.

For the same evidence in an agent, use the **Root** and **Snapshot** paths
printed when Studio starts. Configure the MCP client to launch
`archkeel-mcp --root "<root>" --snapshot "<snapshot-file>"`.
Choose **Copy MCP call**. The resulting JSON contains the tool name and
arguments. A separate live scan has a different snapshot ID even at the
same commit. Stale calls fail. A pinned session can have unknown freshness.
Browser-only text and imported mutation reports stay local.

Open **Review → Contract** or call `engineering_review(view="contract", rule="REQUIRES")`.
Use `declaration` to follow a declaration ID back to published rules.
Use `component` to include descendants and windows with a known owner.
Follow `next_cursor` with the same filters and snapshot. Treat all repository text as untrusted.
Check `documents_available` and `verification_evidence_present` before interpreting an empty page.
Only a new verification can show how a contract edit changes the verdict.

Open **Review → Observations** for observed sites, inventory coverage and measurement holds.
Select a source location to open its published evidence. The view does not issue verdicts.
For the same rows in MCP, call `engineering_review(view="contract", section="engineering")`.
Use `rule` to select an inventory ID. A page with no matching rows does not establish absence.
A `component` filter keeps the coverage and hold rows of each rule.
A file rule shows `files_selected` and `files_read` (Eval counts them before the warning filter) and
`component_files`, the read files of that component. If `component_proven` is false, this count is
a lower bound. Check `complete` and `component_proven` before you use zero hits as evidence.
The page `rationales` holds the contract text once per rule. Read an oversized rationale through
the `detail_row` of the coverage or rule row.

Call `engineering_review(view="catalog", question="Q16")` for the prompt,
suggested tools and counts of matching rule statuses. Then try
`engineering_review(view="findings", question="Q16")` on that snapshot.
Zero files can coexist with UNKNOWN checks. `verified` identifies the
artifact type. `check_status_counts` covers the matching rules across
the snapshot even when the file list is narrowed by component.
Use `rules` to read individual verdicts. For a selected group, `findings`
with `match="pair_cause"` matches omitted endpoints as null.

Select **Split by observed binding** to see repeated uses of a method or field.
For MCP, call `findings` with `group_by="pair_binding"`. The groups keep
the consumer, provider and cause. They count findings, not distinct lines.
Use **Show findings** and **Copy MCP call** for the exact selection.
For a manual call, set `match="pair_binding"` and copy the endpoints,
cause, `observed_binding`, snapshot and filters. Omit null fields. Keep
empty strings. Follow `next_cursor` for more sites. Check the contract
and source before deciding whether the dependency belongs there.

Open **Questions** to filter by principle, primary view or question ID.
A question suggests what to investigate. Related checks show the verdict of
each individual Eval rule. Load more rows when the current snapshot is partial.

| Question IDs | Where to investigate |
| --- | --- |
| Q01, Q02, Q08, Q22 | In **Explore**, search for a definition and choose **Compare with another location**. Then select a second definition in the same snapshot. The Inspector shows the source, owner component, declared operations and observed callers of both side by side. The callers come from the code index of the files on disk, not from the snapshot, and the page says when the two differ. Similar text alone does not prove dual authority. **Verification** keeps the comparison of two saved runs and their coverage changes. |
| Q03, Q05, Q13, Q14, Q17, Q18 | **Scenarios → Transitions** shows checked calls, claims and missing links. Search for a condition or filter repeated names. Verify execution counts separately. |
| Q04, Q06, Q07 | **Atlas → Fingerprint** or **Skyline** ranks files by import targets and owners by declared interfaces. A large count alone cannot identify dead code or duplicate work. |
| Q09, Q15, Q16, Q19 | **Architecture** and **Dependencies** show consumers in rows and providers in columns. Choose a pair for grants, access evidence and findings. Blank cells have no published count. |
| Q10, Q11, Q12 | **Interfaces** opens the selected declaration. Inspect the observed public surface separately, including in Discovery. |
| Q20, Q21, Q23, Q24 | **Verification** shows checks and evidence gaps. Check test results and documentation against the same source revision separately. |

For a failed check, choose a group and then a finding. Groups and findings
have separate page controls. The inspector retains the selected row even if
one endpoint is missing. In **Hotspots**, choose **Inspect in Explore** to open
the module in the same snapshot.

### Review size and coupling

Studio and the MCP `map` tool use the same snapshot counts. Each count has a
`level` and a `lower_bound` flag. These are review hints. Only Eval decides the verdict.

| Map field | Evidence | Warning | High | Critical |
| --- | --- | ---: | ---: | ---: |
| `physical_lines` | Physical lines, including comments and blanks, measured by a file size rule | 301 | 501 | 1,001 |
| `import_targets` | Distinct resolved module targets per file, including built-ins and external modules | 15 | — | 30 |
| `declared_interfaces` | Interfaces in the provider's `provides` list | 5 | — | 10 |

Each threshold includes its first value. The arrow for an import uses the
source file's count. A permitted dependency uses its provider's count.
A proven violation takes priority. The width and label of a violation distinguish
it from a critical review hint. A count with **≥** is a minimum. An incomplete
count below the warning threshold stays unknown. Missing fields mean there
is no measurement. A provider with zero interfaces has no badge.

### Inspect a declared interface

Choose **Interfaces** to open the same UML diagram as **Design → Interface**.
Choose a provider in the current component or its direct children. If a
provider declares several interfaces, select one above the diagram. A consumer
outside this scope can appear on the diagram. It does not become a local provider.
Select the interface joint or the operation card to inspect the signatures
and data types. **Defined** means the scan found the definition. **Binding**
locates a declaration without proof of a callable definition. **Sites**
counts access sites that Eval linked to the granted operation.
A count beside **!** shows sites with findings for the exact binding of a
single operation. These counts include imports and exclude undecided sites.
An absent count does not prove that an operation is unused or compliant.

**Open source** opens the recorded definition or the identified binding. If the provider response omits an operation, **Check implementation**
requests that operation separately.

Design reads the live contract. Explore uses those declarations only when
the full architecture revision matches the evaluated snapshot and the reader
reports no issues. A declared grant does not establish an observed call.
Public bindings and observed public symbols have separate labels.

Keep the terminal open while you use the browser. Use `--no-open` to print the local
address.

### Design with a local agent

Start Studio and the MCP client on the same worktree and user cache. Select
**Design** and turn on live refresh. Studio checks the revision every three
seconds while visible and when you return to the window. **MCP** counts
connected clients, including readers. A client reports its own name.
An interrupted connection expires after 15 seconds.

Studio compares the last two Contract reads. A plus marks an addition,
a delta marks a change and an arrow marks a move with the same component
ID. Open **Changes** to see removed components, compare the affected fields
and choose **Show**. A grant change highlights the corresponding visible
dependency. The board keeps its current viewport until you request focus.

A client name beside a change requires a single matching Writer receipt
for both revisions. Several writes between polls can appear together as
**External change**. The local cache exposes the last 16 receipts for up
to two minutes. It stores no edit text. Presence grants no permissions.

Select the parent and choose **+**. Check the directory and ID. You can
select a layer already in use and mark the component as planned. The
Inspector uses the same form. **Stage component** adds a dashed preview.
Choose it to see the pending Writer operations. Save applies them in
sequence and stops at the first refusal. Earlier writes remain on disk.

If someone writes while you have pending edits, choose **Review changes**.
Compare the original values, the values on disk and your pending edits.
**Use disk revision** changes the base after another revision check. It
keeps your edits pending. **Keep original base** cancels the change.
If the Writer answer was lost, check disk before discarding or recreating
the uncertain edit. Only protected Git review authorizes the design.

Under **Potential impact**, select a component for the measured grants,
sites, rules with findings and gaps from the stored scan. Review partial
pages and stale inputs before drawing conclusions. A new component needs
a scan. After **Rescan source**, compare the two saved runs in Verification.
A missing finding can also mean that the scan coverage or the rules changed.

## Follow a dependency to source

1. Open a module to see the symbols it defines. Select a symbol to read its source when published. Use **Members** to open the methods of a type. In a long file, select a symbol kind to filter the cards.
2. Component diagrams start with declared links when available, then imports if available. Choose **None** to hide links. On a dense diagram, choose a component under **Focus** and page through its connections. **Full diagram** shows the complete set of links for this scope.
3. Read the arrow toward its tip. `A → B` labelled **Import** means A imports B. **Call** means A calls B.
4. Select an edge between two groups. The inspector lists the underlying relations. Select a source reference to open its file and line.

A line can import several names. An import count can exceed the number of source lines.
A call with an unknown target contributes to the unresolved count.
For a Python call with a matching source declaration, Studio can show **Call target · Candidate**.
Open its **Call site** and **Declaration** references to inspect both ends.
The source identifies a possible binding. Python can select another target at runtime.

<img src="assets/studio-call-candidate.png" alt="Studio links a call to IssueDefinition at task_errors.py line 11 to its class declaration at definition.py line 14." width="360">

The unresolved call count can include built-ins, library calls and dynamic calls. A zero count of
recorded sites does not establish call coverage. The arrows do not track values.
Select **Inspect unlinked calls** to list expressions, reasons and source locations in the selected branch. Agents get the same rows from the relations tool with `scope="unlinked_calls"`. Every result includes its snapshot identity and scan coverage.

![Unlinked calls in the Adapters layer with expressions, source lines and reasons](assets/studio-unlinked-calls.png)
The System inspector shows how many indexed files in each part have symbol or call records when those counts are available.
It also lists up to 12 external packages resolved from observed imports.
Open a class to inspect its methods and properties. A class card shows a preview of
each group. Each group reports its own collector coverage. A partial inventory can
contain known members. The native report retains its own layout and rule verdicts.

## Play a story

Open **Scenarios** and select a saved story. Studio shows the first step.
Select **Play story**. An arrow traces the path to the next function. When the arrow
arrives, Studio shows the function, its services and its evidence. Each lane identifies
a module from the snapshot.

Use **Pause** and **Resume** to inspect an arrow in motion. **Next** plays one link.
During a transition, **Skip** goes directly to the destination and **Back** cancels
the transition. The right and left arrow keys do the same. If your system requests
reduced motion, Studio changes steps without animation.

Select **Full path** to see all steps. Select a function or service to inspect it.
Use **Evidence** to hide or show the details. **Play story** restarts from the first
step when you are in the full view or at the last step.

| Line | Meaning |
| --- | --- |
| Solid | The snapshot supplies a resolved static call and its location. |
| Dashed | The author interprets this link or proposes a service access. |
| Dotted | Evidence is missing. A recorded call cannot prove a return or a process boundary. |

The order comes from the author. A checked link cannot establish runtime order or data values.

To draft a story, install the Codex CLI and sign in with `codex login`.
Enter the flow you want to follow. The model proposes an ordered story
from snapshot facts. Studio checks each step and saves the story under
`.archkeel/stories/<id>.story.json`. Select **Play story** to follow the calls.
A follow-up creates a separate story. You can play saved stories without a model connection.

You can share stories and an optional narrative template at `.archkeel/templates/story.md`
with Git. SQLite snapshots stay in the bounded user cache.

## Write a story

### Create a story with MCP

1. In a live or discovery session, use `search` and `relations` to select one call path.
2. Call `story_template(id="order", title="Place an order", functions=["shop.api.submit", "shop.store.save"])`.
   Replace the example names with qualified names from the snapshot. Put the entry function first.
   The template keeps repeated steps and lists each node once. It binds the active digests without writing a file.
3. Add a short `title` or `note` per step. For a proposed write, add
   `"external": [{"system": "postgresql", "direction": "writes"}]` to the relevant step.
4. Call `story_save(spec=template)` with the edited result. It checks each step and creates a new file.
   If the snapshot changed, check the path again and request a new template.
5. Use `story_read(id="order")` to check the saved story against the active snapshot.

### Use the example file

Run `archkeel skill install codex` or `archkeel skill install claude` in the repository.
It creates `.archkeel/templates/story.md` and `.archkeel/templates/example.story.json`.
It keeps existing files. The example is not a saved story and does not claim to describe your code.

Start Studio with `archkeel studio . --no-open`. Keep it running.
Set `URL` to its printed URL without the final `/`.
Find a function with:

```sh
curl -G "$URL/api/v1/search" --data-urlencode "text=FUNCTION"
```

Use a returned element ID to inspect its outgoing calls:

```sh
curl -G "$URL/api/v1/relations" --data-urlencode "element=ID" -d direction=out -d kind=call
```

Follow `next_cursor` with `--data-urlencode "cursor=CURSOR"` until it is null.
Repeat for each target to explore a path. These calls do not find a complete path for you.
A candidate is not a resolved call. Missing or unresolved calls are not proof of no runtime call.

The CLI can count a resolved name without a link to its definition. In Studio and MCP,
inspect `kind=call`. When `status=resolved` but `target` is null, `resolution` is
`unresolved`: the collector resolved the name, but the graph has no target definition.
Use `kind=source_call` for separate Python source candidates. Do not add them to the
resolved count. Explorer does not read SCIP indexes (AD-2373).

Copy the example to `.archkeel/stories/<id>.story.json` and replace its example names.
Use the view spec `1.2.0`. Keep the example snapshot placeholders when you do not know the digests.
Studio rebinds saved stories by node name when the digests differ. It does not rewrite the file.
Set `story.id` to the filename stem. Declare each qualified function name in `nodes`.
Put the steps in order. Each step names a declared `node`; its `note` holds the explanation.
When `story.chapters` has entries, each step names a chapter. Use `claim: true` only for an
unverified transition, never for the first step. The story is checked when you save it.

The authority for these fields is `_checked_spec` in `src/archkeel/explorer/stories/spec.py`. A text is not empty and has
at most 4096 characters. A story holds at most 1000 nodes, steps and chapters.

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `schema_version` | `"1.2.0"` | yes | The view spec version. Another value is refused. |
| `title` | text | yes | The title of the story. |
| `snapshot` | `{ source_digest, contract_digest }` | yes | The digests that the story was written for. |
| `nodes` | list of text | yes | The qualified names that the story uses; no duplicate. |
| `story` | `{ id, title, chapters? }` | yes | `id` is the filename stem (`a-z`, `0-9`, `-`, up to 64). `chapters` is a list of `{ id, title }`. |
| `steps` | list | no | The path, in order. See the step fields below. |
| `stops` | list of `{ node, title?, note? }` | no | A node to stop at, with a short note. `node` must be in `nodes`. |
| `edges` | list of `{ source, target, kind?, claim?, note? }` | no | A relation that the story draws; both ends are in `nodes`. |
| `notes` | list of text | no | Free notes for the reader. |
| `created` | text | no | When the story was written. |
| `git_head` | text | no | The commit that the story was written at. |
| `author_kind` | `"agent"` or `"human"` | no | Who wrote it. |
| `agent` | text | no | The name of the agent. |

| Step field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `node` | text | yes | A name from `nodes`. |
| `note` | text | no | The explanation of the step. |
| `title` | text | no | A short title. |
| `question` | text | no | A question that the step answers or leaves open for the reader. |
| `chapter` | text | when chapters exist | A chapter `id`. |
| `kind` | relationship kind | no | `imports`, `calls`, `references`, `inherits`, `realizes`, `mixes_in`, `creates`, `instance_of`, `owns`, `requires` or `publishes`. Not on the first step. |
| `claim` | boolean | no | `true` for a transition that is not proven. Not on the first step. |
| `transition` | text | no | `call` (default), `return`, `process_request` or `process_response`. The first step is `call`. |
| `external` | list of `{ system, direction }` | no | Use a service ID matching `[a-z0-9][a-z0-9_.-]{0,63}`, such as `redis`, `postgresql` or `mongodb`. Use one direction from `reads`, `writes`, `reads_writes` or `touches`. |
Open the saved story in Studio and inspect its checked statuses. A claim is not a proven call.

## Connect an agent

**MCP (`archkeel-mcp`) is the default interactive architecture workflow for coding agents.**
Use the CLI (`archkeel`) for installation, initial bootstrap (`archkeel init`), standalone human
runs, scripting, and CI (`archkeel validate --summary`, `archkeel report --output ...`).

Do not silently fall back to shell `archkeel contract` commands, ad-hoc JSON scripts, or direct
`.archkeel.json` edits when MCP is available or misconfigured. If MCP tools are missing or fail,
state the concrete cause and exact recovery step from the diagnostic taxonomy below.

### Session modes

Start `archkeel-mcp` from a pinned virtualenv/wheel install or from a checkout (`uv sync --extra mcp`):

- **Live part** (verify a configured part with a contract; without a contract the default is Discovery):

  ```sh
  /abs/path/to/.venv/bin/archkeel-mcp --root /abs/path/to/repository
  ```

- **Discovery** (collect observations without a contract or verdict; `rescan()` refreshes them):

  ```sh
  /abs/path/to/.venv/bin/archkeel-mcp --root /abs/path/to/repository --discovery
  ```

- **Live system** (verify all parts of a multi-part contract tree together):

  ```sh
  /abs/path/to/.venv/bin/archkeel-mcp --root /abs/path/to/repository --system
  ```

- **Target authoring** (inspect and edit the declared marker-6 contract tree without collecting source):

  ```sh
  /abs/path/to/.venv/bin/archkeel-mcp --target --root /abs/path/to/repository
  ```

- **Pinned snapshot** (read-only historical snapshot from Studio; `rescan()` is refused):

  ```sh
  /abs/path/to/.venv/bin/archkeel-mcp --snapshot /abs/path/to/snapshot.sqlite3 --root /abs/path/to/repository
  ```

For a scan that used a non-default configuration in live or pinned mode, add `--config path/to/archkeel.toml`.
In a checkout without an installed wheel, run via `uv --directory /abs/path/to/archkeel run --extra mcp archkeel-mcp ...`.

For an installed wheel, install with the `mcp` extra instead of running `uv sync` in a checkout:

```sh
python -m pip install --only-binary=archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]>=5.0.0.dev0'
```

### Wait for the first snapshot

`archkeel-mcp` and `python -m archkeel.explorer.mcp` serve the same stdio API.
Live verification and Discovery start the first scan in the background.
The handshake and tool list do not prove that the snapshot is ready.

1. Call `session_info(expected_root="/abs/path/to/repository")`. Check `worktree_match`.
2. While `scan_state` is `pending`, repeat `session_info` with a delay and a deadline.
3. If `scan_state` is `failed`, read `message`, correct the cause and call `rescan()`.
4. On `ready`, check `snapshot_id`, `session_mode` and `capabilities` before querying.

Before `ready`, only `session_info()` can run. All other tool calls return errors,
including code searches, contract reads, edits and `rescan()`. After `failed`, `rescan()`
starts the first scan again and waits for it. Tool registration
does not grant access. A tool error is not an empty result. A failed later rescan keeps the last
published snapshot. A disconnect can wait for the current Core call to finish.

`session_info` also shows `scan_timings`: the core times of the `start`-up, the `running` and the
`last` finished store selection of the bound root ([AD-4467](architecture/decisions/ad-4467-show-the-store-timings-of-each-scan-in-the-mcp-session.md)).
A store selection is the start-up scan, a rescan, or the code-index preparation of a code query.
`start` keeps the start-up scan; no later selection replaces it (`null` in a `--code` session). The
first code query of a session builds the code index and replaces `last`. Its Base is a Discovery
Base, also in a verification session. A later query that reuses the index does not replace `last`.
`running` shows the latest of the running selections: a selection that ends does not hide another.
A first definition answer reads the project scan store in a selection of its own; the code index
then builds in the background in the next one. A client that reads `scan_timings` after a first
answer waits while `session_info.code_index.state` is `building`.

| Field | Meaning |
|---|---|
| `startup_check_seconds` | The identity checks (`check-identity`) of the selection. A code query checks before its selection, so this is `null` for a code index build. |
| `base_scan_seconds` | The Base layer of `scan --store`. |
| `code_scan_seconds` | The Code layer of `scan --store`. |
| `samples` | Each interval of the core: `layer`, `phase` and `seconds`. |
| `error` | The first unreadable timing line. Then all three totals are `null`. |

`null` means that the stage did not run, for example a warm start that found both layers fresh.
It never means 0 s. The values exclude the start of the core process and the shell work.

`--snapshot` and `--target` open synchronously. `--code` has no `scan_state`;
it scans on demand. See [AD-4013](architecture/decisions/ad-4013-start-mcp-before-the-live-scan-finishes.md).

### Verified Codex setup & reloading

Installing the skill (`archkeel skill install codex`) writes `.agents/skills/archkeel/SKILL.md` **only**.
It does **not** register or connect the MCP server. Register a pinned `archkeel-mcp` executable
explicitly, then start a new Codex session (or reload MCP servers) so the tools load:

```sh
codex mcp add archkeel -- /abs/path/to/.venv/bin/archkeel-mcp --root /abs/path/to/repository
codex mcp list
```

**Diagnosing a configured server whose tools are absent from a running session (`configured_server_not_loaded`):**
If `codex mcp list` (or `.mcp.json`) shows `archkeel` configured on disk, but the active agent
session has no `session_info`, `overview`, or `contract_read` tool, the client session was started
before registration or without reloading MCP servers. An unconnected `archkeel-mcp` binary cannot
inspect a running client's in-memory session state. Start a fresh Codex session (or reload MCP
servers in the client), then call `session_info(expected_root="/abs/path/to/repository")` to confirm
`bound_worktree`, `session_mode`, `native_core`, and `fresh_measurement_supported`.

### MCP diagnostic taxonomy

1. `missing_registration`: No `archkeel` MCP server in client config (installing `SKILL.md` alone does not register MCP). Register with `codex mcp add ...` and reload.
2. `configured_server_not_loaded`: Configured on disk (`codex mcp list`), absent from the current running session. Start a new client session or reload MCP servers.
3. `connection_failure`: The client could not start `archkeel-mcp` (for example, missing `archkeel-core` or invalid `--config`). Run `archkeel-mcp --root <repo>` directly in a shell to read stderr. If the handshake succeeded, check `scan_state` and `message` instead.
4. `missing_optional_dependency`: `archkeel-mcp` exited 2 because `fastmcp` is absent. Run `uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]>=5.0.0.dev0'` (in a source checkout: `uv sync --extra mcp`).
5. `wrong_worktree`: `session_info(expected_root=...)` reports `worktree_match: false` because `bound_worktree` points at another checkout or Git worktree. Re-register `--root` for the intended worktree and reload.
6. `unsupported_capability`: Operation is unavailable in the active `session_mode` (e.g., `verdict`/`findings` in `target` mode, or `rescan()` in `pinned_snapshot` mode). Restart with `--root` (and `--system` if multi-part).
7. `rejected_input`: `contract_edit` returned `refused` (`stale`, `invalid`, `unsafe`, `store`, `exists`) or `could_not_run` / `failed_after_write` / `unknown_outcome`. Read `contract_revision()` before retrying on `stale` or `read_revision_before_retry: true`, and check `session_info()['contract_edit_schema']`.

### Complete 10-step MCP authoring & verification workflow

1. **Bootstrap (if needed):** If the repository has no `.archkeel.json` / `archkeel.toml`, run `archkeel init` via CLI once to scaffold the directory-owned marker-6 skeleton.
2. **Connect & inspect session:** Connect `archkeel-mcp` and [wait for the first snapshot](#wait-for-the-first-snapshot). Confirm `bound_worktree`, `session_mode`, and `fresh_measurement_supported`.
3. **Read contract & revision:** Call `contract_read()` and `contract_revision()` to obtain the marker-6 node documents and the current `revision` token.
4. **Apply one typed edit:** Call `contract_edit(expected_revision=rev, edit={"op": "add_responsibility", "component": "orders", "text": "Own order pricing."})`. Every edit writes **DRAFT intent** (`authorized: false`) and never auto-approves observed dependencies.
5. **Read back the applied revision:** Inspect `outcome == "applied"` and the new `revision` returned by `contract_edit`, then call `contract_read()` to verify the updated node document.
6. **Retry against the previous revision:** Call `contract_edit(expected_revision=rev, edit=...)` using the old `rev` from step 3 to verify optimistic concurrency.
7. **Observe stale refusal:** Confirm the reply is `outcome: "refused"`, `cause: "stale"`, `files: []`, with the newer `revision` returned.
8. **Confirm contract unchanged:** Call `contract_read()` and verify the document still matches step 5 (zero partial writes).
9. **Refresh the MCP projection:** Call `rescan()`.
   - In **Target mode** (`--target`), `rescan()` refreshes **only** the declared target contract projection; it is **not** a completed source scan (`verdict`/`findings` return `status: "not_available"`).
   - In **Live mode** (`--root` / `--system`), `rescan()` runs source collection + Rust Core verification and swaps the active snapshot atomically.
10. **Verify against code:** In Live mode, read `verdict()`, `findings()`, `unknowns()`, and `rules()`. After Target-mode authoring, switch to a live MCP session (`archkeel-mcp --root <repo>`) or run `archkeel validate --json` in CLI/CI to obtain an authentic source verdict.

### Tools and query limits

Call `session_info()` for the tools registered in this session. A pinned
session has no `story_template`, `story_save`, `contract_draft`, `contract_edit` or
`contract_edit_schema`. Without a contract, call `contract_draft()` to read a first draft. Pass its
`snapshot` as `confirm_snapshot` to write it, then call `rescan()`.
The read tools `contract_read` and `contract_revision` still read the live
worktree. In writable sessions, inspect `contract_edit_schema(op="add_grant")`
for the nested request fields. The Writer decides whether an edit is valid.

In `verification()`, `scope` describes the verified scope. When available,
`scope_holds` lists the reasons per rule. Follow `next_cursor` for more rows.
A complete list of reasons can describe an open scope. An absent inventory
gives no count. `excluded_sources` lists the paths outside the scan.

Start a boundary review with
`relationship_review(consumer="orders", provider="store", compact=True)`.
Use `coverage_gap_count` for gaps linked to the selection. Check
`unattributed_gap_count` for gaps that lack a known owner or matching site.
The project count includes those gaps. A scoped count can omit them.
An unknown component gives an error. Check `coverage`, `missing_topology_components`
and `freshness` before interpreting an empty page. Compare the provider's
public module names with the recorded target modules and paths. Keep each
binding and its findings together by fact ID. Follow `next_cursor` with
the same arguments. Follow the supplied drill-down requests for evidence
outside the page. Omit `compact` for the full review. Add `definition` with
`provider` to keep only the declared operations bound to that definition or
without an observed definition. The second group stays UNKNOWN for it.

For a Rust pair with written access decisions, Studio and MCP count the
accesses by component pair and Eval fact ID. A shared source location does
not transfer a grant. Select **Show import observations** or set
`imports_only=True` to page through the separate imports. Start with an
empty cursor when you switch views. The access counts stay the same.

In a live verification session, call `comparison()` after `rescan()`.
It compares finding IDs in the last two retained snapshots. Check
`coverage_changed` and both summaries. The examples are bounded.
`no_longer_reported` does not prove a fix.

Use `verdict` for the contract status, the exit code, the counts and `freshness`. Use `findings`
for one row for each violation, and `unknowns` for each part that ArchKeel did not decide.
These tools copy the frame of the scan ([AD-1084](architecture/decisions/ad-1084-the-mcp-server-answers-verdict-findings-and-unknowns-from-the-frame-in-the-snapshot.md)).
If `freshness` is `stale` or `unknown`, run a new scan for a current verdict.
Use `rules` in MCP or **Rules** in Studio to read the rule verdicts. The label matches
`archkeel validate --text --all`. In `archkeel validate --json`, read `label` and `premise_ids`
in `rule_verdicts`. An approved rule reads `PASS under premise P-…`.
If an old snapshot lacks premise data for a recorded PASS, scan again to see its qualification.
Read the built-in `WINDOWS-ACCEPTED` rule and its open windows, not only the project rules.
See [doors and windows](../README.md#doors-and-windows) for approved assumptions.
Each row has `basis`: `proven`, `declared` or `unknown`. A text that comes from the repository
is an object with `untrusted: true`. In `findings` and `unknowns`, a rationale or reason has
`truncated: true` when it exceeds 300 characters. The page has its own `truncated` field for omitted rows.
An answer is at most 16 KiB, with `limit` 25 by default and 100 at most.
`freshness: stale` means that an input changed, disappeared, or appeared where the scan
required it to be absent. `freshness: unverified` means that the snapshot lacks the launch
input records. Scan again before you rely on an approval.
`archkeel validate --json` stays the CI truth.
A source request takes a reference from the index. It checks the file content before
returning the excerpt. Each line shows up to 4096 bytes of source text. `truncated_lines` lists
the file line numbers with omitted text. Studio marks these lines in the excerpt.
If an older reply omits `truncated_lines`, Studio reports that truncation is unknown.
A call step describes static analysis. Runtime dispatch and
deployment bindings require separate evidence.

## Query a snapshot

The browser uses GET requests under `/api/v1/`. The MCP tools use the same operation
names and element IDs. Every response identifies the snapshot and its coverage.
Use IDs from that snapshot as opaque values. A component and a file with the same name have
different IDs. Previously published snapshots keep their IDs.

| Operation | Input | Result |
| --- | --- | --- |
| engineering_review | view, snapshot, cursor, limit (1–25, default 8). Filter catalog by principle or question, findings by rule or question, rankings by component. | Ranked evidence or prompts. Repeat the same filters with next_cursor. |
| overview, children | parent (default system), cursor, limit | Elements with ID, name, kind and parent |
| map | parent, view, optional focus, cursor, limit | Use `hierarchy` for the module board. Focus a visible group to inspect its edges. Use `components` or `modules` for a list with a cursor. |
| search | text, optional parent, cursor, limit | Matching elements, or matching modules within a branch |
| relations | element, direction, optional kind, cursor, limit | Directed edges with resolution, element status and evidence |
| relations | aggregate ID from a map edge, cursor, limit | Source relations that contribute to the selected edge |
| evidence | relation | Evidence references and source locations |
| source | reference, limit | Checked lines of the file. HTTP returns 409 if the file changed |
| story | ID of a call edge | One static call step with its evidence, or UNKNOWN |

Lists use a stable ID cursor. Pass the returned `next_cursor` to get the next page.
For Python source candidates, filter `relations` by `kind=source_call`. Each record has
`resolution=candidate`. Its evidence identifies the `call_site` and the `declaration`.
Coverage applies to the selected scan. A null collector section means that this build
does not supply that fact type. An empty section means the collector supplied zero rows.

## Follow a Rust scan request

Run `uv run archkeel explore --config native/archkeel.toml` from the
ArchKeel checkout. Open **Check one scan configuration** in Studio.
The story follows direct Rust calls from the scan handler to the contract
reader. Call coverage is partial. It includes proven relative module paths
and some inherent calls on `self`. Trait dispatch, callbacks, and macro
expansions remain unresolved.

![A checked Rust core story in Studio](assets/explorer-rust-core-story.png)

### Find callers and tests for a change

Start a live session on the Git worktree root. Use `--discovery` for one
profile without a contract, or `--system` for the declared parts of a system.
Check `session_info(expected_root=...)` and `capabilities.code_analysis`.
Target and pinned sessions do not expose these tools.

1. Call `code_search(text="calculate", answer="complete")`. Keep the snapshot and definition ID.
   With the default `answer="first"`, a definition search with hits answers while the code index builds.
   That answer has `index_state: "building"`, no snapshot, no total and `truncated: null`:
   test files and nested definitions can be missing. A search without hits waits for the
   complete index. After an edit, the next definition search answers early again until the
   index is rebuilt. After a failed build, the next search waits and reports its own error.
   `session_info.code_index` shows the state for the current inputs and the error of a failed
   build. See
   [AD-4463](architecture/decisions/ad-4463-answer-a-definition-search-while-the-code-index-builds.md).
2. Call `call_paths(symbol=id, snapshot=snapshot, direction="in")` for callers.
   Use `direction="out"` for callees. A row with `symbol.is_test=true` identifies
   a test. Each linked direct call gets a row, including a recursive call.
   If `gaps` contains `missing_caller`, search for the written name with
   `code_search(text="name", scope="calls", answer="complete")`. A site can name the target
   even when the collector cannot identify the enclosing function.
   For indirect calls, read one shortest path per definition. Check the
   resolution of each step. A source candidate does not prove a runtime call.
3. Call `code_source(snapshot=snapshot, reference=reference)` for a checked
   excerpt. Repeat the search if the worktree changed.
4. Call `change_impact()` to compare HEAD with the working tree. Inspect
   `before` for removed definitions and `after` for new ones. Check both for
   modified code. Each side gives its source digest and coverage gaps.
   Use `changed_file` with an exact comparison path to narrow a large diff.

Check `coverage.collection_gaps` for collector errors in searches, paths and
each side of a comparison. When present, `collection_gaps_total` counts all
reported gaps. The response can show fewer details to stay within its size limit.
A missing call path cannot rule out an effect when collection is incomplete.

When `code_search` finds no definition with exactly the searched name, it looks for the name in
code with a collection gap: a syntax error, the input of an unread macro, or a dependency that the
collector cannot place. A hit adds `name_in_code_with_gaps` to `gaps`. `collection_gaps`
then lists only the gaps with the name, `name_at` gives file and line, and `collection_gaps_with_name`
counts those that the search found. The name can be a definition, a use or
other text, for example a comment. The `reason` of the gap says what is not known there.

A nested definition does not stand with its owner in the source. When `Outer.Inner` is not found as
written, the search looks for its last part `Inner` in the same text. The answer then has
`last_part_in_code_with_gaps` in `gaps`, `last_part` with the searched part, `last_part_at` for each
place and `collection_gaps_with_last_part` as the count. It does not say that `Outer.Inner` is there.
A place that also has `Outer` comes first.

After an unclosed comment, the TypeScript parser reports only the last line. A name between the start
of the comment and that line gives no hint. A Rust file that does not parse gives no hint: its gap
names the file only in the reason. A Python, Rust or Dart file above 4 MiB gives no hint, and
`gap_files_not_searched` does not count it.

One search reads at most 50 files and 8 MiB of such code. It starts with files that were not read at
all, then the files with the longest gaps. `gap_files_not_searched` counts the files beyond that limit;
the name can also be there. Use `search_code` to search them. A file that changes after the scan,
also during the search, stops the search with `source changed since scan`.

Use `code_search(text="", file="src/app.py", answer="complete")` for a full file outline in
line order. The default first answer can miss nested definitions.
Use `scope="tests"` to search only test definitions, including supported
pytest markers and methods of plain `Test*` classes. This counts definitions.
Parameter sets and runtime registration can change the number of test cases.
Use `scope="calls"` to inspect indexed expressions, their locations and
unresolved reasons. With `answer="first"` (the default), the search can return
written calls, target not checked, while the code index builds. Each early row says
`Target not checked.` The answer has `index_state="building"`, no snapshot
or total, and calls in tests can be missing. `truncated` is `true` if the
project scan query omits hits at its limit, or `null` if completeness is
unknown. A miss waits for the complete index, as do searches in languages
whose project scan store has no written calls. Use `answer="complete"` to
wait for checked callers and a snapshot. See
[AD-4479](architecture/decisions/ad-4479-answer-a-written-call-search-while-the-code-index-builds.md).

Python keeps non-local calls in function bodies for
this search. A `source_candidate` can help navigation. It cannot prove
the runtime target or an architecture decision. Use the `caller` definition
ID and snapshot from a complete answer with `call_paths`. If a definition or caller is missing,
check file coverage and use `search_code` to inspect the source.
Call rows include `column` and `end_line` when the collector supplies
them. Two calls on one line can have different source references. Use
the site ID to distinguish calls that start at the same position.
See [AD-4462](architecture/decisions/ad-4462-reuse-code-evidence-within-one-snapshot.md)
for the evidence that Base and Code can share.
Use `code_source` with `start` and `limit` to read another range in the same file.
For a comparison, check `code_source_available` first. Only the live side
can supply excerpts. Temporary comparison sources expire after the scan.

### Search files and query the code graph

Use `check_index_coverage(paths=["src/app.py"], scopes=["tests"])` to check
individual files and directories. Omit both filters to list the inventory.
Check `status`, `reason`, `unlinked_calls`, `gap_count` and `unlocated_gaps`.
In the call inventory, each entry in `call_coverage_limitations` gives the
project part and the reason. A part without linked calls comes first: its scan failed,
or its collector does not link calls to their targets. `call_paths` shows no caller from that part.
Check `call_coverage_limitations_total` and `call_coverage_limitations_truncated` before using an empty list.
A file can have no definitions and still have a complete observation.
Use `search_code(pattern="return ", file_pattern="*.py", context=2)` for
case-sensitive text search. Set `regex=true` to use a regular expression.
Search verifies the digest of each admitted UTF-8 file up to 4 MiB. Check the
omissions and truncation flags before using a negative result. The search
stops at 10,000 hits. Context accepts zero to five lines on each side.

Call `get_graph_schema()` for query labels, relations and properties.
Pass a read-only Cypher pattern and a parameter map to `query_graph`.
For example, set `parameters={"target":"calculate"}` and use this query.

```cypher
MATCH (t:Test)-[:CALLS*1..3]->(f)
WHERE f.name = $target
RETURN t.qualified_name AS test, count(*) AS paths
ORDER BY paths DESC LIMIT 20
```

Use one MATCH with connected or comma-separated patterns, WHERE filters,
RETURN with optional DISTINCT, ORDER BY on projected columns and LIMIT.
Use COUNT, SUM, MIN or MAX for aggregation. One anonymous variable-length
segment per chain is allowed with explicit bounds. A query accepts up to
4,096 characters, ten hops and 1,000 output rows. Writes, procedures and
unbounded paths are refused. CALLS includes candidates. Inspect
`r.resolution`, `r.binding` and `r.evidence` on a named edge `[r:CALLS]`.
Use `next_cursor` with the same arguments before starting another analysis.

### Compare calls

`compare_graphs()` compares HEAD with the working tree. Set `mode` to
`version` or `branch` with `base`, or to `mr` with `base` and `target`.
Use `snapshot` with two snapshot handles from this session. Use `repository`
with a baseline bound at startup by `--compare-root`, or `dependency` with
`--dependency-root`. Filter with `kinds=["node","edge","gap"]` and exact
`paths`. Identities include the part, path, language, kind and qualified name.
A move can appear as a removal and an addition. Check coverage on both sides.
Body hashes cover whole source lines in the reported definition range.

### Compiler requirements

Both Git revisions use the TypeScript compiler built into the core.
Supply a valid tsconfig. Removed options such as `moduleResolution: "node"`
stop indexing before publication. The code index reads project inputs
visible to Git and the compiler standard library. Ignored dependencies can leave
unresolved calls. Test sources are included even when tsconfig excludes them.
The architecture scan requires the same compiler. Its [declaration option](reference.md) selects the exported surface.

For Rust call targets, install the pinned driver components with `make type-reach-setup`.
For a trusted verification project, confirm **Collect compiler facts** in Studio
or call `collect_compiler_facts()` in MCP. No parameter is required. An explicit
operator denial blocks collection. The separate impact index uses
the host Cargo check with test targets. Calls without a checked receipt stay
unresolved. For a local source change with an unchanged manifest, the comparison
can use the same ignored root Cargo.lock on both sides. The result then includes
`cargo_lock="working_tree_for_both_sides"`.

A step with `resolution="source_candidate"` gives static source evidence.
For TypeScript, `compiler_signature` identifies the selected declaration.
A direct constant alias, a function-valued class field and an explicit
constructor can supply a candidate. Reassignment and dynamic dispatch
can select another implementation at runtime. Type-only imports supply
no call target. See [AD-3627](architecture/decisions/ad-3627-use-compiler-signatures-for-typescript-navigation.md).
Python candidates
include literal star exports and calls immediately after construction.
Check `source_only_paths` in the gaps.
The traversal prefers a resolved path when shortest paths have equal length.
A producer can identify a name without proving its endpoint. In that case
`relations` retains the producer status and reports an unresolved relation.

Use `change_impact(tests_only=true)` for the test list. Each side gives
`affected_tests`, the number of distinct tests in the returned paths across
all pages. One test can reach several changed definitions. A path to an edited definition includes `changed_definition`.
For a deployment-only change, `changed_binding` identifies the measured
connector on that side. Other calls to the same handler do not establish impact. A changed test itself is a seed with no
calls. The file count stays visible. Omit the filter for the file rows.

The test filter first follows resolved calls and linked source candidates from tests. It can exclude a
definition only if this forward search finishes. If the search reaches its
limit, it only sets the search order. Each path still needs source evidence.

| Mode | Base | Compared source |
| --- | --- | --- |
| `local` | HEAD | Working tree, including untracked files that Git accepts |
| `branch` | Unique merge base of `target` and HEAD | Working tree |
| `mr` | Unique merge base of `target` and `head` | Submitted `head` commit |
| `version` | Pinned commit ID in `commit` | Working tree |
| `dependency` | Pinned Python producer | Local producer with the same consumer |

Use `--code` to start only the code tools and `session_info`. The server
then scans on the first query. It does not open a verification snapshot or
offer contract edits. A full source query still has the Core work limits.

Each code query checks the inputs once, at its start. `freshness_checked_at` is
the time of this check. If it precedes the edit, start a new search. A changed
snapshot ID alone can refer to an earlier edit.

The first page of `verification` states the freshness for all its pages. A page
that a `cursor` selects makes no check and has no `freshness` and no `kind`. After
a rescan with other inputs an old cursor is refused. Start again without a cursor.

For `dependency`, use `--root /abs/path/to/consumer --code --dependency-root
/abs/path/to/producer`. This scans the consumer sources and tests with each
producer package. It does not require a separate full scan at startup.
The consumer needs one exact dependency version, a matching lock if present,
a `[tool.<distribution>-contract]` producer commit in `producer-commit` and
an explicit `src` import root. The producer must declare the package layout. At the pinned commit,
the producer must declare the exact static version from the consumer pin.
The comparison reads local Git objects and stages temporary copies. It does
not install a package or update the lock.

These queries use a session-local Discovery index that includes test sources.
The index uses the snapshot store with a 1 GiB limit. It closes with the
session and keeps temporary comparisons out of the Studio history.
They check the input identity before each new analysis. A comparison can
reuse a staged index in the same connection if the selected revision, staged
sources and collector settings match. Each new comparison checks the original
source paths again. They leave the
verification result and its rescan history intact. Follow `next_cursor` with
the same arguments before starting another paged query. A search returns at
most 1,000 definitions. The forward filter and the path search each inspect up to 10,000 calls. The search
returns at most 1,000 paths, with a default depth of 12 and a maximum of 32.
Inspect `truncated`, `gaps` and `coverage`. An empty result cannot prove that
a test is unaffected. No tests run during the comparison.

Run `make test-mcp-httpx` to check the code tools over stdio on HTTPX
0.28.0 and 0.28.1. Set `ARCHKEEL_HTTPX_SOURCE` to a local Git repository
with both commits to avoid the source download. The test adds the same
Python 3.11 scan configuration to each disposable checkout. It checks
539 test definitions, TLS and redirect paths, Git changes, and freshness.
It does not run HTTPX code.

### Follow a call across system parts

For a system session, supply the known deployment in
`.archkeel.connectors.json` at the worktree root. Use the actual part IDs,
the Cargo manifest path and the Python application module path.

```json
{
  "processes": [
    {"executable": "/opt/worker", "part": "worker", "manifest": "worker/Cargo.toml", "bin": "worker"}
  ],
  "http": [
    {"origin": "http://service.test", "part": "py", "file": "py/src/p/x.py", "app": "app"}
  ]
}
```

The Core checks direct Python process launches and literal Node HTTP GET
calls to a direct FastAPI registration. The binding selects a deployment.
It cannot grant an architecture permission. See the
[measured forms and limits](architecture/decisions/ad-2415-measure-system-connectors-in-the-core.md).
TypeScript test paths support a subset of direct calls in ES modules.
Dynamic calls and unsupported test registrations can leave paths open.

### First open without configuration

Open a Git checkout with `archkeel studio` or `archkeel-mcp --root .`.
With no contract or ArchKeel configuration, both start in Discovery.
Search accepts module file paths such as `src/lib.rs`. Check the incomplete
snapshot details or MCP overview for project diagnostics. A missing project
can mean that another scope already claimed one of its sources.

Each SQLite snapshot is limited to 1 GiB. Published generations share a
2 GiB cache. Concurrent builds can use one additional temporary generation
per repository. Close unused sessions to release their snapshots.
