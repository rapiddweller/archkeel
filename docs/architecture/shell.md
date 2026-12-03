# The Python shell

The Python shell in `src/archkeel` starts the core binary and presents its frame.
The core calls eval, the only authority for architecture verdicts
([AD-432](decisions/ad-432-the-rust-core-is-the-only-decision-path.md),
[AD-2610](decisions/ad-2610-eval-owns-rule-verdicts.md)).
Archkeel checks the shell with its own core and the contract in
`docs/architecture/target/shell-contract.json` (AD-478). Run `make self-check` to check it.
The target checks the shell, `native/` and the Studio UI in one run. The gate fails only on a missing, malformed or
refused result, a FAIL or a violation; UNKNOWN and gaps never fail it (AD-1260).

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

## Validate and Explorer at runtime

This trace is **static only** at `6bbf20b13`. See the [native execution diagrams](native.md#execution-architecture)
for collection, model binding, eval and report. Both component graphs show imports. The steps
below show calls, process traffic and file access.

### Validate: start, frame and exit

1. **Select the run.** The CLI parses `validate`, resolves the project and config, and locates
   the binary. First-run preparation can draft missing files or refuse before the scan
   (`src/archkeel/cli/core_only.py:50–84,273–311`).
2. **Start the core.** The shell asks a separate Git process for HEAD and dirty state.
   Git writes porcelain v2 text to stdout; the shell decodes it as UTF-8. The shell
   confirms the bundled binary and starts the core with `scan` in argv. A shell thread
   writes a UTF-8 JSON request to stdin and closes the pipe. The core reads the bounded
   payload. It also checks the repository with Git
   (`src/archkeel/cli/core_only.py:142–158,340–360`, `src/archkeel/cli/core_binary.py:42–59`,
   `src/archkeel/cli/native_scan.py:47–79,190–227`, `native/core/src/main.rs:117–148`,
   `native/collect/src/git.rs:30–91`).
3. **Produce the frame document.** The core preflights every system part before collection.
   It checks the contract and capability for each prepared part. It uses the same
   prepared tree for evidence binding.
   The linked collector returns typed facts. Eval decides the rules once per live part.
   Report assembles the part document. For a system, core joins these documents in memory
   and uses eval's system decision
   (`native/core/src/scan.rs:144–178,240–270,312–352`, `native/collect/src/run.rs:41–91`,
   `native/core/src/rules.rs:78–121`, `native/core/src/system.rs:35–55,79–105`).
4. **Read the reply.** The shell drains stdout and stderr in separate threads while the stdin
   thread sends the request. The core writes one JSON frame to stdout. Its heartbeat thread
   writes a plain-text progress marker to stderr at start and when it sees progress. The shell also reads
   optional timing lines on stderr. It waits for the process and joins the pipe threads.
   The shell stops a silent run after 600 seconds or a run that exceeds two hours
   (`src/archkeel/cli/native_scan.py:32–38,204–267`, `native/core/src/main.rs:142–148,189–228,236–267`).
5. **Check and present the frame.** The shell decodes `archkeel-core-frame-1` once. It checks
   the protocol, schema and verdict consistency, and binds the frame to the request and contract.
   It uses the checked document for text, the JSON envelope and requested files. The core owns
   the [frame contract](native.md#step-owners-and-frame-contract). A contract or capability
   refusal arrives on stderr with native exit 2 and no frame. A handled collection error can
   arrive as a gap in a frame. A release panic aborts the core. The shell rejects
   bytes from the abnormal exit before delivery and reports failed execution with no verdict
   (`native/core/src/refusal.rs:43–70`, `native/core/src/scan.rs:260–263,295–298,420–424`,
   `native/Cargo.toml:62–66`, `src/archkeel/cli/native_scan.py:258–267`,
   `src/archkeel/cli/core_frame.py:245–257,290–327,359–379`,
   `src/archkeel/cli/core_only.py:76–84,296–311,340–417`).
6. **Return the CLI exit.** The native exit reports transport status: 0 with a frame, 3 with
   a frame that names a gap, or 2 for a typed refusal with no frame. A write error can
   return 1. The CLI exit uses a separate table: PASS and CONDITIONAL PASS return 0,
   FAIL returns 1, and UNKNOWN returns 2. A refusal or delivery failure returns 2.
   Baseline mode copies the core comparison exit and returns 1 on refusal or delivery failure
   (`native/core/src/main.rs:53,243–261`, `src/archkeel/cli/core_exit.py:38–43,74–98`).

### Explorer: publish, read history and verify current inputs

`archkeel explore` uses a separate path. A normal `validate` does not publish an Explorer
snapshot. Explorer requests topology and Explorer rows through the same scan exchange.
It fingerprints the project, config and binary. It reuses a snapshot for the matching key
or runs a cold scan. With no config, Explorer scans a disposable copy using a drafted
contract. It removes the draft contract from the projection and keeps no verdict for that scan
(`src/archkeel/cli/core_only.py:314–337`, `src/archkeel/cli/core_explorer_identity.py:43–82`,
`src/archkeel/cli/core_explorer.py:41–68,217–244,255–289`).

The Explorer publisher takes the checked frame from the same shell reader. It projects
topology, rule rows, premises, findings and missing evidence into SQLite. It also stores
the configured run's status and CLI exit. Before it publishes,
it checks that the project fingerprint still matches. SQLite commits the private build;
the shell renames it to `<cache>/<repo-key>/<snapshot-key>.sqlite3`. Here `<cache>` is
`$XDG_CACHE_HOME/archkeel/explorer`, or `~/.cache/archkeel/explorer`
(`src/archkeel/cli/core_explorer.py:71–155,175–244,247–252`,
`src/archkeel/explorer_store.py:37–40,139–165,184–211`).

**Evidence stays tied to core IDs.** The Explorer query layer uses frame definition IDs
for resolved calls and evidence IDs for source locations. Name matches supply candidates.
A resolved target needs one complete, untruncated candidate and fact evidence. Source-call
candidates stay candidates. The projection preserves coverage and truncation
(`src/archkeel/explorer_queries.py:72–115,118–135,149–187,268–277`).

| Lock file | Holder and release | Waiter |
|---|---|---|
| `<cache>/<repo-key>/.scanner` | The cold-scan caller holds an exclusive lock across scan and publication. It rechecks for an existing snapshot after acquire. The connection closes on scope exit. | Another cold-scan caller for the repository waits up to 30 seconds (`src/archkeel/cli/core_explorer.py:264–277`, `src/archkeel/explorer_store.py:53–69`). |
| `<cache>/.publisher` | The publisher holds an exclusive lock across the private `.building.sqlite3` build, eviction and rename. The connection closes on scope exit. | A publisher for any repository in the cache waits up to 30 seconds (`src/archkeel/explorer_store.py:53–60,181–211`). |
| `<cache>/.lease-<slot>` | Host and query readers hold a shared lock while the immutable database is open. Eviction takes an exclusive lock for removal. Each connection closes on scope exit. | Readers can wait up to five seconds. Eviction skips a busy slot without waiting (`src/archkeel/explorer_store.py:47–60,73–106,113–136`, `src/archkeel/cli/core_explorer.py:323–333`, `src/archkeel/explorer_queries.py:381–396`). |

The query layer reads the pinned snapshot. The HTTP host sends its replies as JSON to
Studio. The MCP host serves the same query layer and opens the snapshot read-only. Each
client uses a view of the same versioned frame. The query layer owns freshness; it cannot
issue a rule verdict
(`src/archkeel/explorer_queries.py:381–396`, `src/archkeel/cli/core_explorer_http.py:269–292`,
`src/archkeel/explorer_mcp.py:97–109,180–188`, `src/archkeel/explorer_verdict.py:207–231,282–315`).

**History and current verification are separate** ([AD-2997](decisions/ad-2997-keep-historical-verdicts-separate-from-current-verification.md)).
History and verification read the pinned snapshot. The cache key includes the revision.
Freshness checks source and contract fingerprints, recorded file digests and required
absences. It does not compare the revision separately. A mismatch is stale. Unavailable identity
yields UNKNOWN. A fresh snapshot can still record an UNKNOWN verdict
(`src/archkeel/explorer_store.py:23–40`, `src/archkeel/cli/core_explorer_identity.py:43–98`,
`src/archkeel/explorer_verdict.py:178–231`).

| Client | History | Current verification |
|---|---|---|
| MCP | `verdict` returns the stored status and exit with independent freshness. An observed-only snapshot has no stored status and an UNKNOWN basis (`src/archkeel/explorer_mcp.py:103–105`, `src/archkeel/explorer_verdict.py:282–305`). | `verify` returns the stored exit only if fresh. Stale or unavailable freshness or a missing verdict gives `exit_code: 2` (`src/archkeel/explorer_mcp.py:107–109`, `src/archkeel/explorer_verdict.py:309–315`). |
| HTTP | `rules` returns the historical label and freshness. The allow-list has no separate `verdict` route (`src/archkeel/cli/core_explorer_http.py:47–61`, `src/archkeel/explorer_verdict.py:339–346,399–415`). | `verify` passes the current identity to the same query as MCP (`src/archkeel/cli/core_explorer_http.py:47–61,269–281`). |
| Studio | The rules panel displays `Historical: <label> · <freshness>` (`src/archkeel/cli/assets/explorer.js:373–394`). | The panel uses freshness from `rules`. HTTP `verify` is available separately. |

`verify` checks the current inputs against the recorded verdict. It does not rerun eval
or change history (`src/archkeel/explorer_verdict.py:282–315`).

**[3] Explorer paths outside the snapshot.** Story playback checks call locations from
the snapshot. For a process request or response, it also parses the Python source to
check the arguments to `subprocess.run`. It leaves the process target and runtime
unverified. Story playback also uses its own package and call catalogue to label
external systems. The catalogue and syntax check are outside the frame contract
(`src/archkeel/explorer_stories.py:160–221,234–257,298–305`,
`src/archkeel/explorer_story_external.py:49–62,87–120`). On the first report request, the
HTTP host can also run a separate identity-checked scan to get HTML. It caches the report
and does not publish a second snapshot. An in-memory lock serializes report requests
(`src/archkeel/cli/core_only.py:325–337`, `src/archkeel/cli/core_explorer.py:301–331`,
`src/archkeel/cli/core_explorer_http.py:243–263`).

Actual lock contention, query latency and the reuse rate of the snapshot and HTML caches
at this commit are UNKNOWN. The diagram of imports cannot answer those questions.

## Rules that the core cannot say today

- A rule that forbids a library that no module imports (`ast`, `tokenize`, `inspect`): the rule
  selects no module, and that makes the scope of the whole run incomplete. Such a rule cannot PASS.
- `external_dependency_scope` with no allowed source: the contract is refused.
- A rule that a module reads no frame field, or builds no `Status` value: there is no rule kind
  for the use of a name inside a function.
- A rule that the shell never imports the Rust crates: they are not Python modules, and a
  mixed-language contract tree is refused (see AD-478).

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
