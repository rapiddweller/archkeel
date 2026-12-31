"""Counter-examples for the required PR language boundary check."""

import io
import json
import os
import subprocess
from difflib import unified_diff
from urllib.error import HTTPError

import pytest
from test_make_gate import _jobs

from tools import language_boundary as gate
from tools.select_areas import plan_of_change

HEAD = "a" * 40
BODY = """## Language boundary

- Q1: No | No collector source changed.
- Q2: No | No product source changed.
- Q3: No | Claim unchanged.
- Q4: Yes | Removed a redundant pass.
- Replay: HEAD | tests/test_language_boundary.py:1 caught missing evidence
"""
COLLECTOR = "src/engine/collection/collectors/rust/src/calls.rs"
EVAL = "src/engine/eval/src/proof.rs"
RUNNER = "src/engine/collection/runner/src/registration.rs"
BLOCK_MESSAGE = "Move new language decisions out of Eval, Model and Report"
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
        (BODY.replace("Q3: No", "Q3: Yes"), "Q3 is yes"),
        (BODY.replace("Q4: Yes", "Q4: No"), "Q4 is no"),
        (f"<!--\n{BODY}-->", "Language boundary section"),
    ],
)
def test_missing_or_conflicting_attestation_blocks_the_pr(body, message):
    with pytest.raises(ValueError, match=message):
        gate.check(body, "")


def test_collector_change_requires_evidence(capsys):
    patch = patch_for(COLLECTOR, "-old_call();", "+read_tool_output();")
    with pytest.raises(ValueError, match="Q1 needs evidence for the collector source changes"):
        gate.check(BODY, patch)
    assert f"{COLLECTOR}:1 + read_tool_output();" in capsys.readouterr().out


@pytest.mark.parametrize("line", [DECISION, "if name.starts_with('_') {", 'ends_with(".pyi")'])
def test_new_language_decision_in_eval_blocks_the_pr(line):
    with pytest.raises(ValueError, match=BLOCK_MESSAGE):
        gate.check(BODY, patch_for(EVAL, f"+{line}"))


@pytest.mark.parametrize(
    "arms",
    [
        "None => false, Some(RuntimeSiteKind::RustDispatch) => true,",
        "Some(RuntimeSiteKind::RustDispatch) => true, None => false,",
    ],
)
def test_eval_blocks_language_decision_in_either_match_arm(arms):
    patch = patch_for(EVAL, " match site.kind {", f"+    {arms}", "     _ => false,", " }")
    with pytest.raises(ValueError, match="Move new language decisions"):
        gate.check_code(patch)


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
    with pytest.raises(ValueError, match=BLOCK_MESSAGE):
        gate.check(BODY, patch)


def test_moved_line_does_not_count_but_a_copy_does():
    moved = (
        patch_for(EVAL, f"-{DECISION}")
        + "\n"
        + patch_for("src/engine/eval/src/proof_read.rs", f"+    {DECISION}")
    )
    gate.check(BODY, moved)
    with pytest.raises(ValueError, match="Move new language decisions"):
        gate.check(BODY, moved + "\n" + patch_for(EVAL, f"+{DECISION}"))
    crossed_boundary = patch_for(COLLECTOR, f"-{DECISION}") + "\n" + patch_for(EVAL, f"+{DECISION}")
    with pytest.raises(ValueError, match="Move new language decisions"):
        gate.check(BODY, crossed_boundary)


def test_runner_selection_needs_a_location_in_q2():
    patch = patch_for(RUNNER, "+Language::Python => register_python(),")
    evidence = BODY.replace("No collector source changed.", "Registration only.")
    evidence += (
        f"- Tool: `{RUNNER}:1` | Python producer | AGENTS.md:1 registered once | reuse producer\n"
    )
    with pytest.raises(ValueError, match="Name these lines in Q2"):
        gate.check(evidence, patch)
    body = evidence.replace(
        "No product source changed.", f"`{RUNNER}:1` selects the Python collector."
    )
    gate.check(body, patch)


def test_docs_only_pr_still_needs_the_checklist():
    assert plan_of_change(["docs/guide.md"])["run_pr_gate"]
    job = _jobs("check.yml")["gate"]
    step = job.split("- name: Check the language boundary", 1)[1].split("- name:", 1)[0]
    assert "if: ${{ !cancelled() && github.event_name == 'pull_request' }}" in step
    assert "run: python3 tools/language_boundary.py" in step
    assert "continue-on-error" not in step
    patch = patch_for("docs/guide.md", f"+{DECISION}")
    gate.check(BODY, patch)
    with pytest.raises(ValueError, match="Language boundary section"):
        gate.check("", patch)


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


def test_each_changed_collector_needs_its_own_tool_observation():
    python = "src/engine/collection/collectors/python/src/sites.rs"
    patch = patch_for(COLLECTOR, "+read_path();") + "\n" + patch_for(python, "-resolve_alias();")
    body = BODY.replace("No collector source changed.", "Use existing tool outputs.")
    rust = f"- Tool: `{COLLECTOR}:1` | syn ExprPath | AGENTS.md:8 keeps the holder | reuse syn"
    py = f"- Tool: `{python}:1` | Pyrefly SCIP | `README.md:6` resolves alias | reuse SCIP"
    with pytest.raises(ValueError, match="Missing Tool evidence for: collectors/python"):
        gate.check(body + rust, patch)
    with pytest.raises(ValueError, match="changed collection line"):
        gate.check(body + rust + "\n" + py.replace(":1", ":2"), patch)
    for placeholder in ["<output>", "TBD", "`TBD`", "-"]:
        with pytest.raises(ValueError, match="observation"):
            gate.check(body + rust.replace("keeps the holder", placeholder), patch)
    with pytest.raises(ValueError, match="Missing Tool"):
        gate.check(body + f"<!--\n{rust}\n{py}\n-->", patch)
    with pytest.raises(ValueError, match="observation"):
        gate.check(body + rust.replace("AGENTS.md:8", "`<path>:1`"), patch)
    gate.check(body + rust + "\n" + py, patch)


@pytest.mark.parametrize("probe", ["y", "src/main.rs:0 absent", "src/main.rs:3", "no evidence"])
def test_a_changed_line_alone_is_not_a_probe(probe):
    body = BODY.replace("No collector source changed.", "Read target.")
    row = f"- Tool: `{COLLECTOR}:1` | x | {probe} | z"
    with pytest.raises(ValueError, match="probe-path"):
        gate.check(body + row, patch_for(COLLECTOR, "+names.resolve(call);"))


def test_shared_inventory_cannot_hide_a_second_resolver():
    path = "src/engine/collection/syntax-inventory/src/imports.rs"
    patch = patch_for(path, "+use_observation();")
    body = BODY.replace("No collector source changed.", "Reuse the supplied observation.")
    with pytest.raises(ValueError, match="Missing Tool evidence for: syntax-inventory"):
        gate.check(body, patch)
    gate.check(
        body + f"- Tool: `{path}:1` | Java grammar | AGENTS.md:5 supplies ranges | reuse ranges",
        patch,
    )
    gate.check(BODY, patch_for(path.replace("/src/", "/tests/"), "+test();"))


@pytest.mark.parametrize("file", ["build.rs", "src/generated/call.rs"])
def test_collection_checks_production_code_outside_standard_source_paths(file):
    path = COLLECTOR.replace("src/calls.rs", file)
    with pytest.raises(ValueError, match="Q1 needs evidence"):
        gate.check(BODY, patch_for(path, "+own_resolver();"))
    gate.check(BODY, patch_for(path, "+//! Describe a source location."))


def test_replay_and_probe_must_point_into_the_checked_merge():
    patch = patch_for(COLLECTOR, "+read_output();")
    body = BODY.replace("No collector source changed.", "Read target.").replace(
        "HEAD |", f"{HEAD} |"
    )
    body += f"- Tool: {COLLECTOR}:1 | syn | AGENTS.md:1 parsed | reuse"
    gate.check(body, patch, head=HEAD)
    with pytest.raises(ValueError, match="Replay needs"):
        gate.check(body, patch, head="b" * 40)
    for path in ["missing-evidence.rs:1", "AGENTS.md:999999", "AGENTS.md:2", "../AGENTS.md:1"]:
        with pytest.raises((ValueError, gate.subprocess.CalledProcessError)):
            gate.check(body.replace("AGENTS.md:1", path), patch, head=HEAD)
    with pytest.raises(ValueError, match="Unknown probe"):
        gate.check(body.replace("test_language_boundary.py:1", "missing.py:1"), patch, head=HEAD)


def test_scout_counts_only_added_production_lines_across_the_pr(monkeypatch):
    def commits(command):
        assert command[-1] == "HEAD^1..HEAD^2"
        return b"Scout: #42\n"

    first = patch_for(COLLECTOR, *["+observe();"] * 150)
    excluded = patch_for(COLLECTOR.replace("/src/", "/tests/"), "+test();")
    gate.diff_evidence(first + "\n" + excluded + "\n" + patch_for(COLLECTOR + ".md", "+note"))
    more = first + "\n" + patch_for(RUNNER, "-removed();", "+collect();")
    monkeypatch.setattr(gate.subprocess, "check_output", lambda *_: b"Scout: #0\n")
    with pytest.raises(ValueError, match="Scout"):
        gate.diff_evidence(more)
    monkeypatch.setattr(gate.subprocess, "check_output", commits)
    gate.diff_evidence(more)


def test_missing_size_comparison_cannot_pass_as_a_warning():
    gate_job = _jobs("check.yml")["gate"]
    step = gate_job.split("- name: Compare collection and component sizes", 1)[1].split(
        "- name:", 1
    )[0]
    assert "continue-on-error" not in step
    assert "--status success" not in step
    assert "0 incomplete, 0 incompatible" in step


def test_code_only_draft_mode_blocks_eval_decisions_without_pr_body():
    with pytest.raises(ValueError, match=BLOCK_MESSAGE):
        gate.check_code(patch_for(EVAL, f"+{DECISION}"))
    # Collector changes without PR body are allowed in early code-only mode; full PR gate
    # still requires Tool and Replay attestations before merge.
    changes, decisions = gate.check_code(patch_for(COLLECTOR, "+read_tool_output();"))
    assert COLLECTOR + ":1" in next(iter(changes.values()))
    assert decisions == []


def test_code_only_scout_checks_single_parent_multi_commit_and_merge(tmp_path, monkeypatch):
    def git(*args: str) -> str:
        return subprocess.check_output(
            ["git", *args],
            cwd=tmp_path,
            env={
                **os.environ,
                "GIT_AUTHOR_NAME": "Test",
                "GIT_AUTHOR_EMAIL": "t@example.com",
                "GIT_COMMITTER_NAME": "Test",
                "GIT_COMMITTER_EMAIL": "t@example.com",
            },
            text=True,
        ).strip()

    def write_lines(rel: str, count: int) -> None:
        target = tmp_path / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("".join(f"fn f{i}() {{}}\n" for i in range(count)))

    git("init", "-b", "main")
    write_lines(COLLECTOR, 1)
    git("add", ".")
    git("commit", "-m", "base")
    base = git("rev-parse", "HEAD")

    # Single-parent branch, multiple commits, >150 added Collection lines, no Scout -> fails.
    git("checkout", "-b", "feat")
    write_lines(COLLECTOR, 85)
    git("add", ".")
    git("commit", "-m", "first part")
    write_lines(COLLECTOR, 160)
    git("add", ".")
    git("commit", "-m", "second part")

    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("PR_BASE", base)
    with pytest.raises(SystemExit, match="Scout"):
        gate.main(["--code-only"])

    # Valid Scout evidence on an earlier or follow-up commit in the branch range passes.
    write_lines(COLLECTOR, 161)
    git("add", ".")
    git("commit", "-m", "add scout\n\nScout: #42")
    gate.main(["--code-only"])

    # Synthetic CI merge commit (HEAD^1..HEAD^2) continues to pass with --code-only default base.
    git("checkout", "main")
    git("merge", "--no-ff", "feat", "-m", "synthetic merge")
    monkeypatch.delenv("PR_BASE", raising=False)
    gate.main(["--code-only"])


def test_draft_checks_workflow_runs_code_only_boundary_gate():
    draft_job = _jobs("check.yml")["draft-checks"]
    assert "python3 tools/language_boundary.py --code-only" in draft_job
    assert "fetch-depth: 0" in draft_job


def test_indirect_bindings_stay_in_review_without_file_wide_tainting():
    # Codex #5088501269: an inline-test binding must not taint an unrelated production method.
    codex_case = patch_for(
        "src/engine/report/src/base_store/location_index.rs",
        '+let path = "src/größe.rs";',
        "+if let Some(&id) = self.files.get(path) {",
    )
    _, decisions = gate.check_code(codex_case)
    assert decisions == []

    # Same-file indirect bindings require review (Q1-Q4/Replay), not lexical guard resolution.
    indirect = patch_for(
        "src/engine/report/src/render.rs",
        '+const TEST_SUFFIX: &str = ".py";',
        "+if path.ends_with(TEST_SUFFIX) { mark_test(); }",
    )
    _, decisions = gate.check_code(indirect)
    assert decisions == []


@pytest.mark.parametrize(
    "line",
    [
        'const select = (name: string) => [".py", ".rs"].includes(name);',
        'const select = (name: string) => name.indexOf(".py") >= 0;',
    ],
)
def test_studio_arrow_decisions_remain_visible_for_review(line):
    path = "src/studio/src/workspace/map-scope.ts"
    _, decisions = gate.check_code(patch_for(path, f"+{line}"))
    assert decisions == [("src/studio", f"{path}:1", line)]


@pytest.mark.parametrize(
    "path", ["src/engine/model/src/graph.rs", "src/engine/report/src/render.rs"]
)
def test_match_arm_comparing_a_language_extension_is_blocked(path):
    with pytest.raises(ValueError, match="Move new language decisions"):
        gate.check_code(patch_for(path, '+Some(p) => p.eq(".py"),'))


def test_report_extension_and_identity_decisions_blocked_while_opaque_transport_passes():
    for line in (
        '+if path.ends_with(".js") { return; }',
        "+let ext = path.extension();",
        '+if analysis.language_name() == "rust" { return; }',
    ):
        with pytest.raises(ValueError, match=BLOCK_MESSAGE):
            gate.check_code(patch_for("src/engine/report/src/render.rs", line))

    opaque = patch_for(
        "src/engine/report/src/render.rs",
        "+language: analysis.language_name(),",
        "+Some(analysis) => Some(analysis.language_name()),",
        "+const PYTHON_SPACED: JsonStyle = JsonStyle::Spaced;",
        "+if file.is_test == Some(true) { count += 1; }",
    )
    _, decisions = gate.check_code(opaque)
    assert decisions == []

    for arm in (
        "+Language::Rust => return,",
        "+Some(RuntimeSiteKind::RustDispatch) => require_target(),",
        '+Some(a) => if a.language_name() == "rust" { return; }',
    ):
        with pytest.raises(ValueError, match="Move new language decisions"):
            gate.check_code(patch_for("src/engine/report/src/render.rs", arm))


@pytest.mark.parametrize("area", ["report", "model", "eval"])
@pytest.mark.parametrize("target", ["*flag", "* flag"])
@pytest.mark.parametrize(
    "expression",
    ['path.ends_with(".py")', 'analysis.language_name() == "Rust"', "path.extension()"],
)
def test_dereference_does_not_hide_a_language_decision(area, target, expression):
    path = f"src/engine/{area}/src/check.rs"
    line = f"{target} = {expression};"
    with pytest.raises(ValueError, match=BLOCK_MESSAGE):
        gate.check_code(patch_for(path, f"+{line}"))
    _, decisions = gate.check_code(
        patch_for(path, f"+// {line}", f"+/* {line} */", f"+{target} = file.is_test;")
    )
    assert not decisions


def test_eval_model_block_wider_identity_reads_and_allow_is_test():
    for area in ("src/engine/eval/src/rule.rs", "src/engine/model/src/graph.rs"):
        for line in (
            "+let lang = analysis.language();",
            "+Some(analysis) => Some(analysis.language_name()),",
            "+let prof = caps.profile();",
            "+if matches!(x, Language::Rust) {}",
        ):
            with pytest.raises(ValueError, match="Move new language decisions"):
                gate.check_code(patch_for(area, line))
        _, decisions = gate.check_code(patch_for(area, "+if file.is_test == Some(true) {}"))
        assert decisions == []


@pytest.mark.parametrize(("old", "new"), [(1, 4), (4, 1)])
def test_moving_a_report_decision_allows_only_one_copy(old, new):
    path = "src/engine/report/src/render.rs"
    decision = 'if path.ends_with(".py") { mark_test(); }\n'
    after = ["a();\n", "b();\n", "c();\n", "d();\n", "e();\n"]
    before = after.copy()
    before.insert(old, decision)
    after.insert(new, decision)
    moved = "".join(unified_diff(before, after, f"a/{path}", f"b/{path}", n=0))
    _, decisions = gate.check_code(moved)
    assert decisions == []

    after.insert(new + 1, decision)
    copied = "".join(unified_diff(before, after, f"a/{path}", f"b/{path}", n=0))
    _, decisions = gate.diff_evidence(copied)
    assert decisions == [("src/engine/report", f"{path}:{new + 2}", decision.strip())]
    with pytest.raises(ValueError, match=BLOCK_MESSAGE):
        gate.check_code(copied)


def test_report_json_budget_is_not_a_language_decision():
    path = "src/engine/report/src/base_store/finding_rows.rs"
    for line in (
        "if python_spaced_json_len(&holds) <= budget {",
        "if kept.len() > 1 && python_spaced_json_len(&kept) > budget {",
    ):
        changed = line.replace("budget", "budget.saturating_sub(1)")
        assert not gate.check_code(patch_for(path, "-" + line, "+" + changed))[1]
        mixed = line.replace("if ", 'if path.ends_with(".py") && ')
        with pytest.raises(ValueError, match=BLOCK_MESSAGE):
            gate.check_code(patch_for(path, "+" + mixed))


def test_rust_block_comment_is_not_a_decision():
    path = "src/engine/report/src/render.rs"
    comment = patch_for(path, "+/*", '+ * if path.ends_with(".py") {}', "+ */")
    assert not gate.check_code(comment)[1]


def test_rust_decision_after_comment_is_still_checked():
    path = "src/engine/report/src/render.rs"
    code = '+/* neutral */ if path.ends_with(".py") {}'
    with pytest.raises(ValueError, match=BLOCK_MESSAGE):
        gate.check_code(patch_for(path, code))


def test_comment_filter_preserves_collection_evidence_and_decision_line():
    lines = ("+/*", '+ * if path.ends_with(".py") {}', "+ */")
    changes, _ = gate.diff_evidence(patch_for(COLLECTOR, *lines))
    assert set.union(*changes.values()) == {f"{COLLECTOR}:{n}" for n in (1, 2, 3)}
    path = "src/engine/report/src/render.rs"
    decision = 'if path.ends_with(".py") {}'
    _, found = gate.diff_evidence(patch_for(path, *lines, "+" + decision))
    assert found == [("src/engine/report", f"{path}:4", decision)]
