# The Python shell

The Python shell in `src/archkeel` starts the core binary and presents its frame.
The core calls eval, the only authority for architecture verdicts
([AD-432](decisions/ad-432-the-rust-core-is-the-only-decision-path.md),
[AD-2610](decisions/ad-2610-eval-owns-rule-verdicts.md)).
Archkeel checks the shell with its own core and the contract tree in
`.archkeel.json` and `src/archkeel/.archkeel.json` (AD-478). Run `make self-check` to check it.
The target checks the shell, core and Studio in one system run.
See [Gate acceptance](#5-decision-authority-matrix) for the frozen status policy.

## Parts

| Part | Modules | Task |
|---|---|---|
| `entry` | `archkeel`, `archkeel.cli`, `archkeel.cli.__main__` | Start the command line and return the exit code. |
| `commands` | `core_only`, `core_init` | Send the scan identity, print the frame, map the status to an exit code. |
| `arguments` | `core_arguments` | Read the command line into typed options and refuse by name what this line does not serve (AD-596). |
| `locate` | `core_binary` | Find the core binary and read the version of this install. |
| `launch` | `native_scan` | Build the scan request, start the core and return its bytes. |
| `frame` | `core_frame` | Read one frame into typed values. The only part that reads a verdict. |
| `display` | `core_evidence`, `core_explain`, `core_topology` | Decode evidence, the explain part and topology as display values. They give no verdict. |
| `baseline` | `core_baseline` | Read the baseline part of a frame and copy the exit code that the core decided (AD-546). |
| `binding` | `core_binding` | Bind a frame to the request identity and the contract file bytes. |
| `output` | `core_output` | Read the presentation of the core and write the received bytes to one file. |
| `json` | `core_json` | Checked readers and the shared error type. |
| `schema` | `core_schema` | Read enum words, limits and definitions from the schemas that the core generates (AD-596). It does not validate frames; the tests do. |
| `words` | `core_words` | Say in plain words what a machine word means; strip internal numbers from a message (AD-632). |
| `exit` | `core_exit` | The one exit table and the exit code of one run. |
| `text` | `core_text` | The text of a run for a person: header with exit code and reason, then problems, violations, grouped causes. |
| `gaps` | `core_gaps` | The lines of the gaps of a scan: grouped by cause with a count and one example each, and the packages that were not found. |
| `guide` | `core_guide` | The Markdown guide of the topology for a person: components, requirements and layer orders (AD-1121). |
| `help` | `core_help` | The help of the tool and of each command. |
| `skill` | `skill` | Install the coding-agent skill. |
| `init` | `init_draft`, `init_areas`, `init_binding`, `init_preset` | Draft `archkeel.toml`, a first contract and its document from the folder layout and manifests: one configuration, or a system with one part for each language area and the interface of a stated PyO3 binding (AD-626, AD-638, AD-660, AD-784). A preset adds layered or hexagonal rules for names of the user (AD-1087). It reads no source and writes only missing files. |

An arrow points down only. The entry calls the commands, the commands call the other parts, and
no part calls up. Rule `SHELL-REQUIRES-COMPLETE` allows only the arrows in the contract.
`SHELL-NO-*-TO-FRAME` rules name the parts that must not reach the verdict reader.
`SHELL-ONLY-*` rules give each standard-library door (process, arguments, configuration file,
temporary file name, install layout, trace) an explicit owner. The shell uses the standard
library. `SHELL-ONLY-EXPLORER-MCP-USES-FASTMCP` permits FastMCP in the optional MCP entry.

The shell starts the core as a process. That is not an import, so no rule can name the edge
from the shell to the core. `SHELL-ONLY-LAUNCH-STARTS-A-PROCESS` keeps it in one module.

<a id="validate-and-explorer-at-runtime"></a>

## 2. Low-level IS: shell, clients and gate

**STATIC IS · code snapshot `6ca5845abb5caa36b2afbaef5f2be320936bf93b`**, tree `89bd7f7aa15aee150eedcd58797b73b21a2eae69`. Publication is not release acceptance. See the [core flow](native.md#1-high-level-is-architecture) and [four lanes](native.md#3-four-execution-swimlanes).

1. **PARTIAL · frame admission.** Shell keeps its premise checks (`src/archkeel/cli/core_trojan_horses.py:99–100`). Eval's FAIL-premise fix is integrated. Lead centrally executed the real Rust FAIL fixture and Shell-to-SQLite path on earlier candidate `713ecd37f` (`tests/test_explorer_topology_local.py:123–193`). That execution does not authorize `rust_type_reach` for a conditional PASS.
2. **PARTIAL · snapshot and relations.** Explorer publishes a checked SQLite snapshot. The integrated shared call relation preserves the reviewed call fields (`src/archkeel/explorer_queries.py:80–110`). Lead's saved-story adapter control passed on earlier candidate `713ecd37f`; no browser runtime proof follows from it.
3. **PARTIAL · topology reader.** Lead's real local-asset/unowned and Rust-SITE controls passed on `713ecd37f` in the same three-test run. Whole-system, multi-subject and capped-system acceptance remain open. D's earlier reader review was bounded, not full D7 acceptance.

## 3. Client handoffs

**PARTIAL:** D's reader and story changes are integrated on this candidate. Shared relations serve MCP and HTTP; saved-story evidence has a lead-run focused control on `713ecd37f` (`tests/test_explorer_call_projection.py:72`). The test does not prove Studio browser behavior or the B binding boundary. No full D6/D11/D12 acceptance is claimed.

### Historical trace at `7e8c2e0`

The following preserved trace and the later `324580dcd` trace describe earlier code, not this candidate.

### Historical 7e8 shell steps

**STATIC IS · integrated pre-freeze `7e8c2e06132c439fafa2677a56f4b0bfcbd87edb`**, tree `bdfe766994f0d043a79d7771fef6a26ccc464ae6`. It is not the published Draft. See the [core flow](native.md#1-high-level-is-architecture) and [four lanes](native.md#3-four-execution-swimlanes).

1. **PARTIAL · admission.** Shell checks the received frame. Its premise reader rejects premises for a failing rule (`src/archkeel/cli/core_trojan_horses.py:99–100` at this commit). D reported a real Rust FAIL refusal on separate proof `4f8b891e0a75d936dbe55f8f7b0d5e068335f5e0`; independent replay is **UNKNOWN**. This is a safe refusal, not a proven false PASS.
2. **PARTIAL · snapshot.** Explorer writes the frame to SQLite, rechecks the fingerprint, then publishes (`src/archkeel/cli/core_explorer.py:215–221` at this commit). Lead reports two process-lease cases on this exact tree; long-running Studio/MCP lifetime is **UNKNOWN**.
3. **REFUTED · call interface.** The query constructs call rows without all published provenance, evidence class, binding import ID, candidate count and truncation fields (`src/archkeel/explorer_queries.py:80–101` at this commit). Frame-to-client execution comparison is **NOT RUN**.
4. **PARTIAL · delivery.** Lead reports six focused cases on this tree: two lease, three cycle filter and one PASS delivery. Two separate FAIL/UNKNOWN delivery cases also passed. These are bounded checks, not whole-system acceptance.

### Historical 7e8 client handoffs

**PARTIAL:** Explorer story and symbol paths read or classify snapshot information independently of other query consumers. This is a second derivation, not a proven second architecture verdict (`src/archkeel/explorer_stories.py:159–208`; `src/archkeel/explorer_symbols.py:19–94` at `7e8c2e06132c439fafa2677a56f4b0bfcbd87edb`). An executable comparison is **UNKNOWN**.

**Later integration:** A `89923d99d271c83c83cadfe22f2a3b41c78b09e9` changes Eval, not this Shell reader. Lead cherry-picked it to unpublished `4ef41e9b17cbbd5210e393270d595ced80176440`, after the baseline above. C author-reports a successful combined Rust FAIL CLI-to-SQLite replay; an independent replay remains **UNKNOWN**. Do not remove admission checks on that basis.

**Unintegrated:** D's reader for the C `d9b2ca117cf8cf9c90f5f0ee63b16c2ef6446992` topology shape remains work in progress. B and C are not included in the later A integration.

### Historical trace at `324580dcd`

The following trace is preserved as historical evidence, not the current IS.

### Historical shell steps

**STATIC · frozen at `324580dcd`.** See [1. High-level IS architecture](native.md#1-high-level-is-architecture) and [3. Four execution swimlanes](native.md#3-four-execution-swimlanes) for the process boundaries.

| Mark | Step | Input → output |
|---|---|---|
| STATIC | Launch | CLI options, project and Git identity → `archkeel-core-scan-1` JSON on stdin. The shell reads stdout and stderr separately. It stops the core after 600 seconds of silence or two hours total (`src/archkeel/cli/core_only.py:50–93,142–170,340–361`; `src/archkeel/cli/native_scan.py:32–38,47–79,176–267`). |
| STATIC | Check | Native exit and bytes → one `CoreFrame`. The shell checks schema, status consistency, required premise, and request binding. The reader can refuse a native response; it does not issue a replacement verdict (`src/archkeel/cli/core_frame.py:171–185,245–257,270–389`). |
| STATIC | Deliver | Checked frame and original bytes → text, CLI JSON envelope or requested files. JSON file delivery can write the original frame. The envelope removes HTML and `baseline.file`; it removes topology if not requested. An output failure is a command outcome and stays outside the frame (`src/archkeel/cli/core_only.py:364–417`; `src/archkeel/cli/core_delivery.py:49–77,116–138`). |
| STATIC | Add a text hint | The shell derives candidate `.py` paths from collection gap text and asks Git for an ignore rule. An exception gives no entries. A process result is read from stdout without a return-code check (`src/archkeel/cli/core_only.py:180–208`; `src/archkeel/cli/native_scan.py:147–173`). |
| STATIC | Publish Explorer | `explore` requests topology and Explorer rows through the same exchange. The publisher builds a SQLite projection from a checked frame, rechecks identity and renames a completed private snapshot. A matching snapshot can be reused. A drafted contract for observed-only mode contributes no saved verdict (`src/archkeel/cli/core_only.py:314–337`; `src/archkeel/cli/core_explorer.py:185–244,255–289`; `src/archkeel/explorer_store.py:23–40,139–165,175–211`). |
| STATIC | Serve views | MCP and HTTP read a pinned snapshot. HTTP exposes `rules` and `verify`, but no separate `verdict` route. It can start a second, identity-checked scan to get HTML. It caches the result only within its byte limit. Studio renders query replies (`src/archkeel/explorer_mcp.py:97–141,180–188`; `src/archkeel/cli/core_explorer_http.py:47–61,197–220,243–263,269–293`; `src/archkeel/cli/core_explorer.py:301–331`; `src/studio/src/api/studio-api.ts:12–22,35–50`). |
| STATIC | Run gate and gallery | Self-check accepts command exits 0–2 for inspection and judges the saved result and system document. The gallery reads the CLI envelope, summarizes it and links artifacts that exist (`Makefile:215–228`; `tools/self_check_gate.py:56–144`; `tools/report_gallery.py:94–109,145–181,260–277`). |

<a id="explorer-publish-read-history-and-verify-current-inputs"></a>

### Historical client handoffs

- **STATIC.** `validate` and `report` use the checked frame directly. They do not publish an Explorer snapshot. `explore` takes the snapshot route. Its publisher holds the repository write lock during a cold scan. SQLite commits before rename (`src/archkeel/cli/core_only.py:273–337,364–390`; `src/archkeel/cli/core_explorer.py:255–289`; `src/archkeel/explorer_store.py:139–165,184–211`).
- **STATIC.** On MCP, `verdict` returns history with independent freshness. `verify` returns exit 2 if the snapshot is stale, lacks a verdict or cannot be verified. When fresh, it returns the historical exit. It does not rerun eval. Standard map, relation and story queries identify the snapshot without recomputing freshness (`src/archkeel/explorer_verdict.py:207–231,282–315`; `src/archkeel/explorer_queries.py:381–411`; `src/archkeel/explorer_stories.py:250–258`).
- **STATIC.** Studio's rules panel names the verdict as historical and shows freshness. A story checks snapshot definitions and calls. It reports no evidence for process transitions. External systems remain author claims (`src/studio/src/explorer.ts:357–378`; `src/archkeel/explorer_stories.py:177–208,211–248`; `src/archkeel/explorer_story_external.py:22–31`).

## 4. Responsibility and interface matrix

**Historical IS:** the matrices and inventories below record `324580dcd` where marked STATIC. DECIDED sections state the target.

| Mark | IS owner | Interface and responsibility |
|---|---|---|
| STATIC | Shell launch and reader | `ScanRequest` over stdin; core exit and stdout → `CoreFrame`. The shell owns process control and response admission (`src/archkeel/cli/core_only.py:340–361`; `src/archkeel/cli/native_scan.py:176–267`; `src/archkeel/cli/core_frame.py:290–327`). |
| STATIC | CLI delivery | `CoreFrame`, original bytes and output options → artifacts, envelope and command exit (`src/archkeel/cli/core_delivery.py:49–77,116–138`; `src/archkeel/cli/core_only.py:364–417`). |
| STATIC | Explorer publisher and query | Checked frame and `SnapshotIdentity` → pinned SQLite index and query rows. The publisher maps facts as well as storage keys. MCP and HTTP call the query layer (`src/archkeel/cli/core_explorer.py:175–244`; `src/archkeel/explorer_queries.py:268–300,381–411`; `src/archkeel/explorer_mcp.py:21–87,120–141`; `src/archkeel/cli/core_explorer_http.py:269–293`). |
| STATIC | Studio | HTTP JSON → view. Generic `api<T>` trusts the JSON type. The source excerpt has a separate checked reader (`src/studio/src/api/studio-api.ts:12–22,31–50`). |
| STATIC | Gate and gallery | Saved frame or CLI envelope → acceptance result or product view. The gate checks statuses, violations and system part membership; the gallery builds its index (`tools/self_check_gate.py:56–144`; `tools/report_gallery.py:94–109,145–181`). |

## 5. Decision-authority matrix

**STATIC.** This matrix records decision authority at `324580dcd`.

| Decision | IS owner and evidence |
|---|---|
| Response admission | STATIC — Shell checks semantic invariants, including passing rule rows and scope premise presence. It rejects a contradictory frame; no new verdict (`src/archkeel/cli/core_frame.py:171–185,270–389`). |
| CLI exit and artifact result | STATIC — Shell maps PASS/CONDITIONAL PASS → 0, FAIL → 1, UNKNOWN → 2. A baseline can supply the comparison exit. A refusal or failed delivery is 2 normally and 1 in baseline mode (`src/archkeel/cli/core_exit.py:38–98`). |
| Historical reply and freshness | STATIC — Explorer compares current fingerprints, saved file digests and required absences. `verify` can refuse a current claim without changing history (`src/archkeel/explorer_verdict.py:178–231,282–315`). |
| Call and symbol class, component and finding basis | STATIC — Explorer checks target ID, status, candidate count and evidence class to recalculate call resolution. It infers symbol member kinds and ownership, constructs property rows, and maps finding basis and lineage. It assigns aggregate edge resolution by kind (`src/archkeel/explorer_queries.py:87–115`; `src/archkeel/explorer_symbols.py:19–94`; `src/archkeel/cli/core_explorer.py:81–134`; `src/archkeel/explorer_map.py:130–147`). |
| Rule view and labels | STATIC — CLI assembles premise IDs, status labels and open-window summaries. It keeps the frame's verdict status (`src/archkeel/cli/core_exit.py:118–180`). |
| Story, direction and coverage class | STATIC — Explorer classifies checked story steps as proven, claim or unknown. Studio derives hop proof, map styling, direction labels and completeness wording from reply fields (`src/archkeel/explorer_stories.py:159–208`; `src/studio/src/explorer-story.ts:20–30`; `src/studio/src/explorer-map-view.ts:41–47`; `src/studio/src/explorer-map.ts:180–193`; `src/studio/src/explorer-story-routes.ts:78–102`; `src/studio/src/explorer.ts:39–54,174–191`). |
| Gate acceptance | STATIC — Gate separately judges whether the result meets CI policy. It accepts PASS or CONDITIONAL PASS and rejects unsupported rule statuses, UNKNOWN, FAIL, violations, or bad part membership. Its count mismatch check only tests counts above the number of listed rows (`tools/self_check_gate.py:27–33,56–144`; `src/archkeel/cli/core_exit.py:38–44`). |

## 6. Information contract: snapshot projection and acceptance

**STATIC.** The [frame model and field inventory](native.md#6-information-contract-frame-entities-ids-and-fields) distinguish missing source links from losses in a client view.

| Mark | Frame information | SQLite and client output |
|---|---|---|
| STATIC | Window, approval, premises and rule links | Approved window objects are omitted. Open windows become gap rows with snapshot-local numbers, cause, action and optional location text. The snapshot does not store `rule_windows`, `window_patterns` or `explained` as structures. Rule views retain premise IDs and counts, plus selected reason text (`src/archkeel/cli/core_explorer.py:122–155`; `src/archkeel/cli/core_exit.py:149–180`; `src/archkeel/explorer_verdict.py:107–165`). |
| STATIC | Evidence, calls and imports | Source location IDs become path/line hashes. Call resolution is recomputed. The import evidence query can reconstruct an aggregate edge's evidence from matching `FACT` import sites when the retained sample is short (`src/archkeel/explorer_queries.py:72–115,280–291,339–352`; `src/archkeel/explorer_source.py:73–102`). |
| STATIC | Topology, violations and coverage | Snapshot coverage stores selected fields. It omits `topology.budgets` and the separate `layers` list; component rows retain their declared layer. Findings reduce details to subject, basis, one location and derived component IDs (`src/archkeel/explorer_queries.py:172–216,268–300`; `src/archkeel/cli/core_explorer.py:81–120`; `src/archkeel/explorer_verdict.py:134–148`). |

**STATIC · acceptance scenario.** Ask MCP for all windows of a component, with approvals, premises, witnesses and source references. `map` and `children` give component identities and hierarchy. `rules` gives premise IDs and open-window counts. `unknowns(kind="window")` gives open-window summaries. `evidence` and `source` serve relationship locations. No tool returns the required window records (`src/archkeel/explorer_mcp.py:21–43,76–87,120–141`; `src/archkeel/explorer_verdict.py:386–415`).

## 7. Decided client and gate boundary

**DECIDED · not implemented.** [The owner decisions](native.md#owner-decisions) and [binding round-4 handoffs](native.md#binding-round-4-handoffs) define the client boundary. D consumes and validates C's versioned frame. Preserve provenance, IDs and coverage. No fallback reconstruction. Studio and MCP share domain query semantics. A display group is never a real system component.

**DECIDED.** The CLI semantic check stays a boundary check. The gate reads status and run outcome; make gates on run outcome. A failed or refused run has no current verdict. No verdict is not UNKNOWN. Completed Discovery requires no contract and gives no verdict. Completed Verification binds its eval verdict to the confirmed contract. A missing required contract is a refusal. Bind mode and outcome so Discovery cannot satisfy Verification; transport failure can leave no frame.

**DECIDED · acceptance scenario.** For windows of a component, query the published owner relation and preserve each window's origin, approval, premises, witness and evidence references. Show explicitly unresolved owners. Studio and MCP use the same domain query. The [projection criteria](native.md#projection-versus-redundancy) apply to both.

## 8. IS against DECIDED target: shell and client invariants

| ID | DECIDED invariant | IS state at `324580dcd` and evidence |
|---|---|---|
| I1 | The shell projects the eval verdict as an exit only for a completed run. | **holds** — `exit_for` uses the verdict path only for `Outcome.VERDICT`, after successful delivery. The baseline uses its own comparison exit (`src/archkeel/cli/core_exit.py:47–59,74–98`). |
| I2 | A crash or refusal is a distinct run outcome, never UNKNOWN or PASS. | **violated** — The envelope has a distinct outcome. Native execution failure has no status, but other refusal paths can publish UNKNOWN (`src/archkeel/cli/core_only.py:76–93,472–493`). |
| I3 | The shell adds no observation. | **violated** — `_ignored_modules` adds Git observations from paths it derives from gap prose ([U6](native.md#u6)). |
| Q1 | Clients filter, group, index, link and visualize. | **holds** — Indexed queries and Studio views perform these operations. The extra classifications violate Q2 (`src/archkeel/explorer_queries.py:268–300,381–411`; `src/studio/src/explorer-map.ts:175–197`). |
| Q2 | Clients do not classify. | **violated** — Explorer recomputes call resolution and finding basis. Studio treats resolved hops as proven ([IS decision authority](#5-decision-authority-matrix)). |
| Q3 | History and current are distinguishable. | **holds** — `verdict` labels history, and `verify` checks freshness without changing the historical verdict (`src/archkeel/explorer_verdict.py:207–231,282–315`). |
| Q4 | Clients check transport without judging. | **violated** — The CLI checks the frame without judging, but Studio's generic JSON reader does not validate replies at runtime (`src/archkeel/cli/core_frame.py:290–327`; `src/studio/src/api/studio-api.ts:12–22,31–50`). |
| Q5 | Studio and MCP use the same domain query semantics; synthetic display groups are typed as presentation. | **violated** — Shared operations call the same query function, but observed-only snapshot projection still stores layout groups as `component` rows (`src/archkeel/explorer_mcp.py:21–43`; `src/archkeel/cli/core_explorer_http.py:269–281`; `src/archkeel/cli/core_explorer.py:158–172,224–240`; `src/archkeel/explorer_queries.py:190–208`). |

**STATIC · [U7](native.md#u7).** Make accepts exit 2 before the gate reads the saved frame. That frame does not carry a later delivery failure. **UNKNOWN:** whether the self-check command can reach that combination (`Makefile:215–228`; `src/archkeel/cli/core_delivery.py:49–77`; `src/archkeel/cli/core_only.py:389–407`). The decided gate reads the run outcome as well as status.

## 9. Removal and extension boundaries

### Client removals and preconditions

| DECIDED removal | Required condition |
|---|---|
| Client classification, fallback reconstruction and lossy window/evidence projection | The publisher carries decisions, IDs, origin and ownership links, coverage and provenance. The component-window query reads those records, including an explicit unresolved owner. |
| `_ignored_modules` shell observation | Remove it or publish the information as a collector fact with provenance. The CLI must not reconstruct it from gap text. |
| Inline HTML, premise prose and duplicate gate inference | Render from the checked frame. The gate reads status and run outcome. Keep delivery failures separate from verdicts. |

**DECIDED.** One producer and one consumer path per semantic handoff. Coordinate a breaking contract change. No dual readers, dual writers or temporary compatibility path.

### Extension boundaries

| Extension | STATIC today | DECIDED target boundary |
|---|---|---|
| New client | CLI uses the checked frame. Studio and MCP use the SQLite projection, which cannot expose all frame records ([snapshot projection](#6-information-contract-snapshot-projection-and-acceptance)). | Add a transport or presentation adapter to the same domain information. Do not add a new source of decisions. |
| New MCP query | An operation is exposed through MCP registration and the SQLite query layer. Missing window links and rows need source and projection changes today (`src/archkeel/explorer_mcp.py:21–87,120–141`; `src/archkeel/explorer_queries.py:381–411`). | Query published IDs, relations and coverage through shared domain semantics. Do not reconstruct missing facts. |
| New Studio view | A view can use existing HTTP rows. New data can require publisher, index, query and route changes (`src/archkeel/cli/core_explorer.py:175–244`; `src/archkeel/cli/core_explorer_http.py:47–61,217–218`; `src/studio/src/api/studio-api.ts:12–22`). | Add presentation over the same information as MCP. No core or model change for a view of existing information. Type synthetic groups as presentation. |
| Agent story | The existing checker links snapshot definitions and calls. It can label a step proven from snapshot evidence. External systems are author claims (`src/archkeel/explorer_stories.py:159–208,211–248`; `src/archkeel/explorer_story_external.py:22–31`). | Agent text stays a claim. Link published evidence and provenance without changing its class. No new story feature in round 4. |
| Interview agent proposing contract changes | CLI can produce a draft; current observed-only Explorer uses one as scan input in a temporary copy (`src/archkeel/cli/init_draft.py:391–413`; `src/archkeel/cli/core_explorer.py:41–68`). | An agent can ask and propose. A draft is typed apart from confirmed intent. Only the owner confirms the contract. No interview feature in round 4. |

**DECIDED.** New evidence sources use [the producer boundary](native.md#extension-boundaries). No new client or query changes which component owns a fact, assignment or judgment.

**STATIC.** The generated component graph below records imports. It does not show process calls or SQLite publication.

<!-- archkeel-component-graph -->
```mermaid
flowchart LR
    n_0["arguments"]
    n_1["baseline"]
    n_2["binding"]
    n_3["commands"]
    n_4["display"]
    n_5["entry"]
    n_6["exit"]
    n_7["frame"]
    n_8["gaps"]
    n_9["guide"]
    n_10["help"]
    n_11["init"]
    n_12["json"]
    n_13["launch"]
    n_14["locate"]
    n_15["output"]
    n_16["schema"]
    n_17["skill"]
    n_18["text"]
    n_19["words"]
    n_21["explorer-host"]
    n_22["explorer-mcp"]
    n_23["explorer-query"]
    n_24["explorer-store"]
    n_25["storyboard"]
    n_0 --> n_7
    n_0 --> n_11
    n_1 --> n_12
    n_1 --> n_19
    n_2 --> n_12
    n_3 --> n_0
    n_3 --> n_1
    n_3 --> n_2
    n_3 --> n_6
    n_3 --> n_7
    n_3 --> n_9
    n_3 --> n_10
    n_3 --> n_11
    n_3 --> n_12
    n_3 --> n_13
    n_3 --> n_14
    n_3 --> n_15
    n_3 --> n_17
    n_3 --> n_18
    n_3 --> n_19
    n_3 --> n_21
    n_4 --> n_12
    n_4 --> n_16
    n_5 --> n_3
    n_6 --> n_7
    n_7 --> n_1
    n_7 --> n_2
    n_7 --> n_4
    n_7 --> n_12
    n_7 --> n_15
    n_7 --> n_16
    n_8 --> n_4
    n_8 --> n_7
    n_8 --> n_19
    n_9 --> n_4
    n_10 --> n_0
    n_10 --> n_6
    n_10 --> n_7
    n_11 --> n_16
    n_13 --> n_7
    n_13 --> n_12
    n_13 --> n_14
    n_14 --> n_12
    n_15 --> n_12
    n_16 --> n_12
    n_18 --> n_1
    n_18 --> n_4
    n_18 --> n_6
    n_18 --> n_7
    n_18 --> n_8
    n_18 --> n_12
    n_18 --> n_19
    n_19 --> n_12
    n_21 --> n_0
    n_21 --> n_2
    n_21 --> n_6
    n_21 --> n_7
    n_21 --> n_11
    n_21 --> n_12
    n_21 --> n_13
    n_21 --> n_14
    n_21 --> n_23
    n_21 --> n_24
    n_21 --> n_25
    n_22 --> n_13
    n_22 --> n_23
    n_22 --> n_24
    n_22 --> n_25
    n_23 --> n_24
    n_25 --> n_15
    n_25 --> n_24
```
