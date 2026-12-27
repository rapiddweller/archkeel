"""Counter-examples for the required PR language boundary check."""

import io
import json
from urllib.error import HTTPError

import pytest
from test_make_gate import _jobs

from tools import language_boundary as gate
from tools.select_areas import plan_of_change

HEAD = "a" * 40
BODY = f"""## Language boundary

- Q1: No | No collector source changed.
- Q2: No | No product source changed.
- Reviewer: independent reviewer | {HEAD} | Q1: No | Q2: No
"""
COLLECTOR = "src/engine/collection/collectors/rust/src/calls.rs"
EVAL = "src/engine/eval/src/proof.rs"
RUNNER = "src/engine/collection/runner/src/registration.rs"
DECISION = "Some(RuntimeSiteKind::RustDispatch) => require_target(),"


def patch_for(path, *lines):
    return f"diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n" + "\n".join(
        lines
    )


@pytest.mark.parametrize(
    ("body", "message"),
    [
        ("## Verification", "Language boundary section"),
        (BODY.replace("Q1: No |", "Q1: |"), "Q1 needs a yes/no answer"),
        (BODY.replace("Q1: No |", "Q1: No |\n- Q1: No |"), "Use one Q1"),
        (BODY.replace("Q2: No |", "Q2: Yes |", 1), "Q2 is yes"),
        (BODY.replace("| Q1: No |", "| Q1: Yes |"), "Reviewer answered yes"),
        (BODY.replace(HEAD, "b" * 40), "reviewed commit must be the current PR head"),
        (f"<!--\n{BODY}-->", "Language boundary section"),
    ],
)
def test_missing_or_conflicting_attestation_blocks_the_pr(body, message):
    with pytest.raises(ValueError, match=message):
        gate.check(body, HEAD, "")


def test_collector_change_requires_evidence(capsys):
    patch = patch_for(COLLECTOR, "-old_call();", "+read_tool_output();")
    with pytest.raises(ValueError, match="Q1 needs evidence for the collector source changes"):
        gate.check(BODY, HEAD, patch)
    assert f"{COLLECTOR}:1 + read_tool_output();" in capsys.readouterr().out


@pytest.mark.parametrize("line", [DECISION, "if name.starts_with('_') {", 'ends_with(".pyi")'])
def test_new_language_decision_in_eval_blocks_the_pr(line):
    with pytest.raises(ValueError, match="Move new language decisions out of Eval and Model"):
        gate.check(BODY, HEAD, patch_for(EVAL, f"+{line}"))


@pytest.mark.parametrize(
    "patch",
    [
        patch_for(EVAL, '+let native = analysis.display_name().eq("Rust");'),
        patch_for(
            "src/engine/model/src/library.rs",
            "+enum Dialect { Native, Other }",
            "+let dialect = match self.ecosystem() {",
            "+    Ecosystem::Cargo => Dialect::Native,",
            "+    _ => Dialect::Other,",
            "+};",
        ),
    ],
)
def test_reading_a_language_identity_before_the_decision_blocks_the_pr(patch):
    with pytest.raises(ValueError, match="Move new language decisions out of Eval and Model"):
        gate.check(BODY, HEAD, patch)


def test_moved_line_does_not_count_but_a_copy_does():
    moved = (
        patch_for(EVAL, f"-{DECISION}")
        + "\n"
        + patch_for("src/engine/eval/src/proof_read.rs", f"+    {DECISION}")
    )
    gate.check(BODY, HEAD, moved)
    with pytest.raises(ValueError, match="Move new language decisions"):
        gate.check(BODY, HEAD, moved + "\n" + patch_for(EVAL, f"+{DECISION}"))
    crossed_boundary = patch_for(COLLECTOR, f"-{DECISION}") + "\n" + patch_for(EVAL, f"+{DECISION}")
    with pytest.raises(ValueError, match="Move new language decisions"):
        gate.check(BODY, HEAD, crossed_boundary)


def test_runner_selection_needs_a_location_in_q2():
    patch = patch_for(RUNNER, "+Language::Python => register_python(),")
    with pytest.raises(ValueError, match="Name these lines in Q2"):
        gate.check(BODY, HEAD, patch)
    body = BODY.replace("No product source changed.", f"`{RUNNER}:1` selects the Python collector.")
    gate.check(body, HEAD, patch)


def test_docs_only_pr_still_needs_the_checklist():
    assert plan_of_change(["docs/guide.md"])["run_pr_gate"]
    job = _jobs("check.yml")["gate"]
    step = job.split("- name: Check the language boundary", 1)[1].split("- name:", 1)[0]
    assert "if: ${{ !cancelled() && github.event_name == 'pull_request' }}" in step
    assert "run: python3 tools/language_boundary.py" in step
    assert "continue-on-error" not in step
    patch = patch_for("docs/guide.md", f"+{DECISION}")
    gate.check(BODY, HEAD, patch)
    with pytest.raises(ValueError, match="Language boundary section"):
        gate.check("", HEAD, patch)


@pytest.fixture
def github(monkeypatch):
    for key, text in {
        "GH_TOKEN": "test-token",
        "GITHUB_API_URL": "https://api.github.example",
        "GITHUB_REPOSITORY": "owner/repo",
        "PR_NUMBER": "42",
        "PR_HEAD": HEAD,
    }.items():
        monkeypatch.setenv(key, text)
    monkeypatch.setattr(gate.subprocess, "check_output", lambda *args, **kwargs: "")


def test_api_failure_and_missing_token_fail_closed(github, monkeypatch):
    def unavailable(request, *, timeout):
        raise HTTPError(request.full_url, 503, "Service Unavailable", {}, None)

    monkeypatch.setattr(gate, "urlopen", unavailable)
    with pytest.raises(SystemExit, match="HTTP Error 503"):
        gate.main()
    monkeypatch.setenv("GH_TOKEN", "")
    with pytest.raises(SystemExit, match="Missing GH_TOKEN"):
        gate.main()
    monkeypatch.delenv("GH_TOKEN")
    with pytest.raises(SystemExit, match="GH_TOKEN"):
        gate.main()


def test_rerun_reads_live_text_as_data(github, monkeypatch):
    corrected = BODY.replace("No product source changed.", "$HOME; `pwd` & | <>")
    bodies = iter(["Old PR text", corrected])

    def get_pr(request, *, timeout):
        assert request.full_url == "https://api.github.example/repos/owner/repo/pulls/42"
        assert request.get_header("Authorization") == "Bearer test-token"
        return io.BytesIO(json.dumps({"body": next(bodies), "head": {"sha": HEAD}}).encode())

    monkeypatch.setattr(gate, "urlopen", get_pr)
    with pytest.raises(SystemExit, match="Language boundary section"):
        gate.main()
    gate.main()
