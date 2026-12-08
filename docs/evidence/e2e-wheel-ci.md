# E2E on the installed wheel in hosted CI

Status: proposal. The patch `e2e-wheel-ci.patch` is not applied. Apply it with
`git apply docs/evidence/e2e-wheel-ci.patch`.

The patch adds one step to the job "Native wheel: macOS arm64" in `native-wheels.yml`. The step runs
`tests/test_e2e_v6_workflow.py` and `tests/test_e2e_v6_browser.py` with `ARCHKEEL_E2E_WHEEL` set to
the wheel that the job built. The tests create a clean Python 3.12 venv, install the wheel with the
`mcp` extra, and start `archkeel`, `archkeel studio` and `archkeel-mcp` from that venv.

Facts and unknowns:

- Node 22 is already installed by the job (`actions/setup-node`). The browser tests do not use it:
  the Studio harness drives headless Chrome over the DevTools pipe (`tests/explorer_support.py`).
  No Playwright is installed.
- Chrome: the test finds `/Applications/Google Chrome.app`. The `macos-15` image lists Chrome, but this
  was not run on the hosted runner. UNKNOWN until the first run. Without Chrome the browser test
  fails when `CI` is set.
- Python 3.12: `uv venv --python 3.12` downloads it when the runner has none. Not verified on the runner.
- `uv run --locked --extra mcp` installs the dev group of the checkout for pytest. The job runs the
  wheel from a venv below `tmp_path`, not from the checkout (the test asserts this).
- Runner time: local run on an Apple arm64 machine, wheel already built: about 13 s for the workflow
  test and about 1 minute for the browser test. Expect +3 to +5 minutes on the runner (venv install
  and Chrome start). The job has a 30 minute limit; its current duration is not measured here.
