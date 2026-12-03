# The Python shell

The Python shell in `src/archkeel` starts the core binary and presents its frame.
The core calls eval, the only authority for architecture verdicts
([AD-432](decisions/ad-432-the-rust-core-is-the-only-decision-path.md),
[AD-2610](decisions/ad-2610-eval-owns-rule-verdicts.md)).
Archkeel checks the shell with its own core and the contract in
`docs/architecture/target/shell-contract.json` (AD-478). Run `make self-check` to check it.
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
| `schema` | `core_schema` | Check a frame against the one schema that the core generates from its types (AD-596). |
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

**STATIC · frozen at `324580dcd`.** See [1. High-level IS architecture](native.md#1-high-level-is-architecture) and [3. Four execution swimlanes](native.md#3-four-execution-swimlanes) for the process boundaries.

| Mark | Step | Input → output |
|---|---|---|
| STATIC | Launch | CLI options, project and Git identity → `archkeel-core-scan-1` JSON on stdin. The shell reads stdout and stderr separately. It stops the core after 600 seconds of silence or two hours total (`src/archkeel/cli/core_only.py:50–93,142–170,340–361`; `src/archkeel/cli/native_scan.py:32–38,47–79,176–267`). |
| STATIC | Check | Native exit and bytes → one `CoreFrame`. The shell checks schema, status consistency, required premise, and request binding. The reader can refuse a native response; it does not issue a replacement verdict (`src/archkeel/cli/core_frame.py:171–185,245–257,270–389`). |
| STATIC | Deliver | Checked frame and original bytes → text, CLI JSON envelope or requested files. JSON file delivery can write the original frame. The envelope removes HTML and `baseline.file`; it removes topology if not requested. An output failure is a command outcome and stays outside the frame (`src/archkeel/cli/core_only.py:364–417`; `src/archkeel/cli/core_delivery.py:49–77,116–138`). |
| STATIC | Add a text hint | The shell derives candidate `.py` paths from collection gap text and asks Git for an ignore rule. An exception gives no entries. A process result is read from stdout without a return-code check (`src/archkeel/cli/core_only.py:180–208`; `src/archkeel/cli/native_scan.py:147–173`). |
| STATIC | Publish Explorer | `explore` requests topology and Explorer rows through the same exchange. The publisher builds a SQLite projection from a checked frame, rechecks identity and renames a completed private snapshot. A matching snapshot can be reused. A drafted contract for observed-only mode contributes no saved verdict (`src/archkeel/cli/core_only.py:314–337`; `src/archkeel/cli/core_explorer.py:185–244,255–289`; `src/archkeel/explorer_store.py:23–40,139–165,175–211`). |
| STATIC | Serve views | MCP and HTTP read a pinned snapshot. HTTP exposes `rules` and `verify`, but no separate `verdict` route. It can start a second, identity-checked scan to get HTML. It caches the result only within its byte limit. Studio renders query replies (`src/archkeel/explorer_mcp.py:97–141,180–188`; `src/archkeel/cli/core_explorer_http.py:47–61,197–220,243–263,269–293`; `src/archkeel/cli/core_explorer.py:301–331`; `studio/src/studio-api.ts:12–22,35–50`). |
| STATIC | Run gate and gallery | Self-check accepts command exits 0–2 for inspection and judges the saved result and system document. The gallery reads the CLI envelope, summarizes it and links artifacts that exist (`Makefile:215–228`; `tools/self_check_gate.py:56–144`; `tools/report_gallery.py:94–109,145–181,260–277`). |

<a id="explorer-publish-read-history-and-verify-current-inputs"></a>

## 3. Client handoffs

- **STATIC.** `validate` and `report` use the checked frame directly. They do not publish an Explorer snapshot. `explore` takes the snapshot route. Its publisher holds the repository write lock during a cold scan. SQLite commits before rename (`src/archkeel/cli/core_only.py:273–337,364–390`; `src/archkeel/cli/core_explorer.py:255–289`; `src/archkeel/explorer_store.py:139–165,184–211`).
- **STATIC.** On MCP, `verdict` returns history with independent freshness. `verify` returns exit 2 if the snapshot is stale, lacks a verdict or cannot be verified. When fresh, it returns the historical exit. It does not rerun eval. Standard map, relation and story queries identify the snapshot without recomputing freshness (`src/archkeel/explorer_verdict.py:207–231,282–315`; `src/archkeel/explorer_queries.py:381–411`; `src/archkeel/explorer_stories.py:250–258`).
- **STATIC.** Studio's rules panel names the verdict as historical and shows freshness. A story checks snapshot definitions and calls. It reports no evidence for process transitions. External systems remain author claims (`studio/src/explorer.ts:357–378`; `src/archkeel/explorer_stories.py:177–208,211–248`; `src/archkeel/explorer_story_external.py:22–31`).

## 4. Responsibility and interface matrix

| Mark | IS owner | Interface and responsibility |
|---|---|---|
| STATIC | Shell launch and reader | `ScanRequest` over stdin; core exit and stdout → `CoreFrame`. The shell owns process control and response admission (`src/archkeel/cli/core_only.py:340–361`; `src/archkeel/cli/native_scan.py:176–267`; `src/archkeel/cli/core_frame.py:290–327`). |
| STATIC | CLI delivery | `CoreFrame`, original bytes and output options → artifacts, envelope and command exit (`src/archkeel/cli/core_delivery.py:49–77,116–138`; `src/archkeel/cli/core_only.py:364–417`). |
| STATIC | Explorer publisher and query | Checked frame and `SnapshotIdentity` → pinned SQLite index and query rows. The publisher maps facts as well as storage keys. MCP and HTTP call the query layer (`src/archkeel/cli/core_explorer.py:175–244`; `src/archkeel/explorer_queries.py:268–300,381–411`; `src/archkeel/explorer_mcp.py:21–87,120–141`; `src/archkeel/cli/core_explorer_http.py:269–293`). |
| STATIC | Studio | HTTP JSON → view. Generic `api<T>` trusts the JSON type. The source excerpt has a separate checked reader (`studio/src/studio-api.ts:12–22,31–50`). |
| STATIC | Gate and gallery | Saved frame or CLI envelope → acceptance result or product view. The gate checks statuses, violations and system part membership; the gallery builds its index (`tools/self_check_gate.py:56–144`; `tools/report_gallery.py:94–109,145–181`). |

## 5. Decision-authority matrix

Every TARGET cell is a **PROPOSED TARGET** for the owner's joint decision.

| Decision | IS owner and evidence | TARGET owner |
|---|---|---|
| Response admission | STATIC — Shell checks semantic invariants, including passing rule rows and scope premise presence. It rejects a contradictory frame; no new verdict (`src/archkeel/cli/core_frame.py:171–185,270–389`). | Protocol owner defines invariants. Shell enforces them at the boundary. |
| CLI exit and artifact result | STATIC — Shell maps PASS/CONDITIONAL PASS → 0, FAIL → 1, UNKNOWN → 2. A baseline can supply the comparison exit. A refusal or failed delivery is 2 normally and 1 in baseline mode (`src/archkeel/cli/core_exit.py:38–98`). | CLI owns operational outcome and process exit. Preserve the eval verdict and baseline outcome as separate values. |
| Historical reply and freshness | STATIC — Explorer compares current fingerprints, saved file digests and required absences. `verify` can refuse a current claim without changing history (`src/archkeel/explorer_verdict.py:178–231,282–315`). | Snapshot service owns freshness. Eval continues to own the recorded verdict. |
| Call and symbol class, component and finding basis | STATIC — Explorer checks target ID, status, candidate count and evidence class to recalculate call resolution. It infers symbol member kinds and ownership, constructs property rows, and maps finding basis and lineage. It assigns aggregate edge resolution by kind (`src/archkeel/explorer_queries.py:87–115`; `src/archkeel/explorer_symbols.py:19–94`; `src/archkeel/cli/core_explorer.py:81–134`; `src/archkeel/explorer_map.py:130–147`). | Model publishes normalized relations and ownership. Eval publishes finding basis. Indexes can filter, group and link those values. |
| Rule view and labels | STATIC — CLI assembles premise IDs, status labels and open-window summaries. It keeps the frame's verdict status (`src/archkeel/cli/core_exit.py:118–180`). | Presentation owns labels and summaries of complete published lists. It does not decide the premise or window link. |
| Story, direction and coverage class | STATIC — Explorer classifies checked story steps as proven, claim or unknown. Studio derives hop proof, map styling, direction labels and completeness wording from reply fields (`src/archkeel/explorer_stories.py:159–208`; `studio/src/explorer-story.ts:20–30`; `studio/src/explorer-map-view.ts:41–47`; `studio/src/explorer-map.ts:180–193`; `studio/src/explorer-story-routes.ts:78–102`; `studio/src/explorer.ts:39–54,174–191`). | Author owns claims. Collector and model publish evidence class and relations. Eval owns any policy verdict. Story and Studio show provenance and limits as published. |
| Gate acceptance | STATIC — Gate separately judges whether the result meets CI policy. It accepts PASS or CONDITIONAL PASS and rejects unsupported rule statuses, UNKNOWN, FAIL, violations, or bad part membership. Its count mismatch check only tests counts above the number of listed rows (`tools/self_check_gate.py:27–33,56–144`; `src/archkeel/cli/core_exit.py:38–44`). | CI owns acceptance policy. Use one explicit policy on validated outcomes and delivery status. Keep it separate from architecture verdicts. |

## 6. Information contract: snapshot projection and acceptance

**STATIC.** The [frame model and field assessment](native.md#6-information-contract-frame-entities-ids-and-fields) distinguish missing source links from losses in a client view.

| Mark | Frame information | SQLite and client output |
|---|---|---|
| STATIC | Window, approval, premises and rule links | Approved window objects are omitted. Open windows become gap rows with snapshot-local numbers, cause, action and optional location text. The snapshot does not store `rule_windows`, `window_patterns` or `explained` as structures. Rule views retain premise IDs and counts, plus selected reason text (`src/archkeel/cli/core_explorer.py:122–155`; `src/archkeel/cli/core_exit.py:149–180`; `src/archkeel/explorer_verdict.py:107–165`). |
| STATIC | Evidence, calls and imports | Source location IDs become path/line hashes. Call resolution is recomputed. The import evidence query can reconstruct an aggregate edge's evidence from matching `FACT` import sites when the retained sample is short (`src/archkeel/explorer_queries.py:72–115,280–291,339–352`; `src/archkeel/explorer_source.py:73–102`). |
| STATIC | Topology, violations and coverage | Snapshot coverage stores selected fields. It omits `topology.budgets` and the separate `layers` list; component rows retain their declared layer. Findings reduce details to subject, basis, one location and derived component IDs (`src/archkeel/explorer_queries.py:172–216,268–300`; `src/archkeel/cli/core_explorer.py:81–120`; `src/archkeel/explorer_verdict.py:134–148`). |

**STATIC · acceptance scenario.** Ask MCP for all windows of a component, with approvals, premises, witnesses and source references. `map` and `children` give component identities and hierarchy. `rules` gives premise IDs and open-window counts. `unknowns(kind="window")` gives open-window summaries. `evidence` and `source` serve relationship locations. No tool returns the required window records (`src/archkeel/explorer_mcp.py:21–43,76–87,120–141`; `src/archkeel/explorer_verdict.py:386–415`).

**PROPOSED TARGET.** Add an authoritative **`Window` → `Component.id`** relation, with explicit ambiguity or absence. Preserve window ID, approval, premise, witness and location references in the published index. Query those keys. Keep source origin and coverage visible. This requires work in the publisher, SQLite and MCP even after the frame supplies the missing owner link.

## 7. Justified target architecture: client boundary

1. **PROPOSED TARGET.** Let CLI, report, MCP, HTTP, Studio and the gate consume one checked, versioned frame. Keep snapshot indexing and freshness in Explorer. Retain the identity and coverage of the input frame.
2. **PROPOSED TARGET.** Build a new view from published facts, IDs and classes. Add an index or route when the API does not expose them. Change the frame only when the domain owner must publish new information.
3. **PROPOSED TARGET.** Deliver an HTML artifact from the same frame and distinguish artifact delivery from a verdict. Gate acceptance reads the command outcome and the frame without reclassifying the evidence.

## 8. IS against TARGET: client evidence and open decisions

| Mark | IS finding or digest correction | PROPOSED TARGET |
|---|---|---|
| REFUTED | **E7/E8.** Clients do more than display frame decisions. Explorer derives call resolution, class membership and violation basis. Studio treats a resolved hop as proven. This is snapshot evidence, not proof of a runtime return. CLI operational exits also do not always equal the eval verdict ([decision matrix](#5-decision-authority-matrix); `src/archkeel/explorer_stories.py:193–208`). | Preserve source classes and qualifications. Give delivery its own outcome. |
| STATIC | **E7 clarification.** Snapshot loss includes the layer list and budgets, not all layer data. Per-component layer survives. The production story checker uses snapshot calls; it does not parse source for subprocess arguments ([projection table](#6-information-contract-snapshot-projection-and-acceptance); `src/archkeel/explorer_stories.py:159–208`). | Keep adequate source rows and IDs for new views. Do not treat an omitted projection field as missing source evidence. |
| STATIC | **E1/E8 corrections.** Git ignore launch errors and timeouts give an empty result. A nonzero process exit is not checked. `tools/report_gallery.py:94–109` summarizes the envelope; the subprocess code without a return-code check is at `tools/report_gallery.py:156–181,260–277`. The generic Studio API has no runtime decode; the source excerpt reader is an exception (`src/archkeel/cli/native_scan.py:147–173`; `studio/src/studio-api.ts:12–22,35–50`). | Read an explicit outcome at process and query boundaries. Keep client presentation separate from that outcome. |
| REFUTED | **Gate comments and older shell text.** UNKNOWN alone is not green: the gate accepts PASS and CONDITIONAL PASS only. Gaps without a rejected status or another rejection condition do not automatically fail the gate. The violation-count check detects only counts above listed rows, not both directions (`tools/self_check_gate.py:27–33,70–86,97–144`; `src/archkeel/cli/core_exit.py:38–44`). | Specify acceptance once. Retain rejection of malformed or incomplete results without treating a count as an architecture decision. |
| STATIC | Adding a Studio view can be Studio-only if the API already supplies its data. A new snapshot projection can need publisher, index, query and route changes. A missing source relation also needs its owner to publish it (`src/archkeel/cli/core_explorer.py:175–244`; `src/archkeel/explorer_queries.py:268–300,381–411`; `src/archkeel/cli/core_explorer_http.py:47–61,217–218`). | Make indexes and views replaceable. Prove the component-window query before claiming this boundary is complete. |

| UNKNOWN | What remains to decide or verify |
|---|---|
| U8 — Gate delivery failure | The gate can read a saved frame after CLI exit 2. It cannot see a later artifact failure recorded only in the envelope. Whether the self-check command can reach that combination is unverified (`Makefile:215–228`; `src/archkeel/cli/core_delivery.py:49–77`; `src/archkeel/cli/core_only.py:389–407`). Confirm reachability before changing acceptance and delivery handling. |
| U9 — Snapshot and report costs | Actual cache reuse, lock contention, retained-frame size and the cost of replacing the report rescan are unmeasured. Establish a budget and identity guarantees before removing the scan fallback or enlarging the snapshot. |
| U10 — Client migration | Which client versions depend on synthetic rows, generated source references and history response shapes. Confirm parity, bounds and a versioning path before removing the old projections. |

## 9. Removal candidates and preconditions

| PROPOSED TARGET removal | Precondition |
|---|---|
| Explorer and Studio recomputation of evidence class, symbol kind, finding basis and ownership | Source owners publish the needed classes and links. MCP and Studio keep equivalent navigation, evidence, coverage and explicit unknowns. Keep layout and wording. |
| Anonymous window gap projection and new location hashes | The index retains source window, fact and evidence IDs. It can resolve the MCP acceptance query and serve source safely, including references from old snapshots during migration. |
| Shell Git ignore inference from gap prose | The collection owner supplies a typed ignore fact or an explicit unavailable result. The shell can keep the useful hint without reading the repository again. |
| Explorer report fallback scan and inline HTML delivery | A checked artifact is bound to the same snapshot and frame identity. Preserve bounded storage, freshness checks and output failure reporting. |
| Duplicate gate status or artifact inference and gallery acceptance by file presence | One validated outcome carries verdict, baseline and delivery separately. Establish U8 and keep an explicit CI acceptance policy. Check each system part against the intended inputs. |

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
