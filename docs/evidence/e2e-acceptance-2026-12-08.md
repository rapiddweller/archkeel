# Installed-wheel acceptance workflow (macOS arm64)

Status of this note: the test side of the acceptance. The install, start and manual steps for a
person are in [AD-3207](../architecture/decisions/ad-3207-studio-is-the-base-of-architecture-authoring.md)
(sections "Install and start" and "Authoring workflow, start and manual acceptance"). This note does
not repeat them.

## What runs

Two test files use the fixture `fixtures/e2e-v6-python` (two components, one typed public operation,
one unwanted dependency of `cli` on `app.lib.internal`).

- `tests/test_e2e_v6_workflow.py`: CLI, Studio HTTP and MCP chain; stale edit; retired formats.
- `tests/test_e2e_v6_browser.py`: the vertical slice in a real headless Chrome on the installed wheel.

Each step starts a real process from a clean Python 3.12 venv that holds only the wheel
(`archkeel`, `archkeel studio`, `archkeel-mcp`, the bundled Core, the packaged Studio assets).

## Commands

Build the wheel from the commit under test, then run the tests against it:

```
make studio-ui-generate
ARCHKEEL_BUNDLE_NATIVE=1 ARCHKEEL_ALLOW_BUILD=1 uv build --wheel --no-sources --out-dir dist/native
ARCHKEEL_E2E_REQUIRE_WHEEL=1 ARCHKEEL_E2E_WHEEL="$PWD"/dist/native/archkeel-*-py3-none-macosx_11_0_arm64.whl \
  uv run --locked --extra mcp python -m pytest -p no:xdist -q -rs \
  -k "(wheel and not source) or authorization" \
  tests/test_e2e_v6_workflow.py tests/test_e2e_v6_browser.py
```

`ARCHKEEL_E2E_REQUIRE_WHEEL=1` makes a missing or invalid wheel a failure. Without it the wheel
tests skip. Hosted CI sets it: the PR gate job `wheel-e2e` calls `native-wheels.yml` with
`macos_arm64_only: true`, and the macOS arm64 job runs the command above.

## Steps, status and evidence

`archkeel init` drafts a Cargo workspace only. On this Python fixture it refuses by name. The
contract is therefore initialized through the Writer (`init_contract`, `add_component`) by the CLI,
MCP or Studio. The test asserts the refusal.

| Step | Positive evidence | Negative evidence | Status |
|---|---|---|---|
| 1 discovery | `kind: discovery`; imports and symbols counted | `verification: null`; verdict status `null`; no contract file | automated |
| 2 initialize through the Writer; measure | FAIL: rule `REQUIRES`, `app.cli.main`, `src/app/cli/main.py:1`, target `app.lib.internal` | `archkeel init` on Python exits 2, names the Cargo limit, writes nothing | automated |
| 3 agent edits by MCP | 22 tools listed; `contract_edit` applies the typed operation and the grant; `authorized: false` | the grant covers `api.decide` only | automated |
| 4 Studio and MCP read one revision | Studio shows the MCP revision; after the browser edit the CLI and MCP read the new one | a stale edit from the old revision is refused (`stale`) | automated |
| 5 files on disk | the diff holds exactly the lib and cli nodes; the signature is persisted | no other file changed | automated |
| 6 authorization | the Studio text names the protected Git review | the test never approves and never sets `decided_by` | MANUAL |
| 7 access to the internal fails | FAIL in the CLI and in the Studio panel, with rule, file, line | no grant to `internal` exists | automated |
| 8 refactor `cli` | `cli` imports `decide` | the contract bytes are identical before and after | automated |
| 9 PASS, same revision | the frame `contract_revision` is equal at FAIL and PASS (needs `harness-rev-1`) | UNKNOWN `contract_hygiene_not_ported` while S8 is open: the candidate is PARTIAL | red until S8 |
| 10 before and after | two kept snapshots: old one reads FAIL, new one PASS | not reached while step 9 is red | red until S8 |
| retired formats | each form refused with `RETIRED FORMAT`, its name, `5.0` | nothing written | automated |

Open assertions, not written yet because the product fields do not exist on `cutover/v6`: the
individual `signature_conformity` rule row (the fixture does not carry the rule yet) and the final
frame and verification field names of the Data owner.

## Signature: three places

- Declared: the contract holds `signature` with the contract builtin types (`integer`, `bool`).
- Measured: the collector reads the code (`amount: int -> bool`). Python's `int` is correct here.
- Enforced: the Eval verdict. This is the S8 work. Until it lands the verdict is UNKNOWN.

## CI-ONLY (not verified locally)

- Google Chrome at `/Applications/Google Chrome.app` on `macos-15`. The step fails if it is absent.
- Python 3.12 download by `uv venv --python 3.12` on the runner.
- The matrix expression `fromJSON(inputs.macos_arm64_only && ... || ...)` in `native-wheels.yml`
  (`actionlint` 1.7.7 accepts it; GitHub's runtime evaluation is the open point).
- Runner time of the new `wheel-e2e` job (one wheel build plus the tests).
