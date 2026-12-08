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

## Steps and status

| Step | Status |
|---|---|
| 1 discovery: observed facts, no verdict | automated |
| 2 draft contract; measured FAIL with rule, file, line | automated |
| 3 agent edits through MCP (typed operation, grant) | automated |
| 4 Studio shows the MCP revision; human edit; one revision for Studio, CLI, MCP | automated |
| 5 files on disk, declared signature | automated |
| 6 authorization | MANUAL: the protected Git review; the test skips with the reason `MANUAL (step 8)` |
| 7 access to the internal fails (CLI and browser) | automated |
| 8 refactor `cli`; contract bytes unchanged; no grant to `internal` | automated |
| 9 PASS on the same revision | red until S8 (`contract_hygiene_not_ported`): the candidate is PARTIAL |
| 10 before/after from the two kept snapshots | not reached while step 9 is red |
| stale edit; retired formats by name | automated |

The manual step has no local command. A person creates a branch, commits the contract revision,
opens a pull request and merges it after a review by someone else on the protected branch. The test
never approves and never sets `decided_by`.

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
