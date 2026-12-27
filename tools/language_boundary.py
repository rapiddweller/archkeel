"""Check PR attestations and visible language decisions, not compiler semantics.

A rebuilt type rule can contain no language marker. The reviewer must read the source.
"""

import json
import os
import re
import subprocess
from collections import Counter
from pathlib import PurePosixPath
from urllib.request import Request, urlopen

COLLECTOR = re.compile(r"src/engine/collection/collectors/[^/]+/src/")
BLOCKED = {"src/engine/eval", "src/engine/model"}
IDENTITY_READ = re.compile(
    r"(?:\.|::)\s*(?:display_name|language_name|profile_name|ecosystem)\s*\("
)
SOURCE = {".rs", ".py", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"}
LANGUAGE = re.compile(
    r"(?i)(?:\b|(?<=_))(?:python|typescript|kotlin|dart|java|rust)(?:\b|_|(?=(?-i:[A-Z])))"
    r"""|(?:\.|['"])(?:rs|py[iw]?|tsx?|[cm]ts|java|kts?|dart)\b"""
    r"|__(?:init|all)__|\b(?:rustc|pyrefly|tsconfig|pubspec)\b"
    r"""|(?:starts_with|startswith|startsWith|strip_prefix)\(\s*['"]_"""
)
DECISION = re.compile(
    r"\b(?:if|elif|match|matches|case|ends_with|endswith|endsWith|starts_with|startswith|"
    r"startsWith|strip_prefix|strip_suffix|extension|switch)\b|=>|===?|!==?"
)


def diff_evidence(patch: str) -> tuple[list[str], list[tuple[str, str, str]]]:
    """Return collector changes and added candidates, with locations in the checked merge."""
    collector_changes: list[str] = []
    added: list[tuple[str, str, str]] = []
    removed: Counter[tuple[str, str]] = Counter()
    path = ""
    in_hunk = False
    for line in patch.split("\n"):
        if line.startswith("diff --git "):
            in_hunk = False
        elif not in_hunk and line.startswith(("--- ", "+++ ")) and line[4:] != "/dev/null":
            if not line.startswith(("--- a/", "+++ b/")):
                raise ValueError("Cannot read a quoted source path in the diff.")
            path = line[6:].removesuffix("\t")
        elif line.startswith("@@ "):
            before, after = re.findall(r"[-+](\d+)", line.split(" @@", 1)[0])
            old_line, new_line = int(before), int(after)
            in_hunk = True
        elif in_hunk and line.startswith(("+", "-")):
            is_addition = line[0] == "+"
            number = new_line if is_addition else old_line
            new_line += is_addition
            old_line += not is_addition
            code = line[1:].strip()
            if COLLECTOR.match(path):
                collector_changes.append(f"{path}:{number} {line[0]} {code}")
                continue
            source = PurePosixPath(path)
            if source.suffix not in SOURCE or {"tests", "generated"}.intersection(source.parts):
                continue
            if path.startswith("src/studio/") and path.endswith("-validate.ts"):
                continue  # Generated schema validators repeat the schema and the validator runtime.
            if code.startswith(("//", "# ", "/*", "*", "#[derive")):
                continue
            depth = 3 if path.startswith("src/engine/") else 2
            area = "/".join(source.parts[:depth])
            if (area in BLOCKED and IDENTITY_READ.search(code)) or (
                LANGUAGE.search(code) and DECISION.search(code)
            ):
                if is_addition:
                    added.append((area, f"{path}:{number}", code))
                else:
                    removed[area, code] += 1
    # A move within one area changes a location. A move into a new area changes its responsibility.
    new_decisions = []
    for area, location, code in added:
        if removed[area, code]:
            removed[area, code] -= 1
        else:
            new_decisions.append((area, location, code))
    return collector_changes, new_decisions


def check(body: str, head: str, patch: str) -> None:
    collector_changes, decisions = diff_evidence(patch)
    for change in collector_changes:
        print(change)
    for _, location, code in decisions:
        print(f"{location}: {code}")
    if any(area in BLOCKED for area, _, _ in decisions):
        raise ValueError("Move new language decisions out of Eval and Model. See the lines above.")

    text = re.sub(r"<!--.*?(?:-->|$)", "", body, flags=re.DOTALL)
    boundaries = re.findall(
        r"^## Language boundary[ \t]*\r?\n(.*?)(?=^#{1,2} |\Z)", text, re.MULTILINE | re.DOTALL
    )
    if len(boundaries) != 1:
        raise ValueError("Add one ## Language boundary section from the PR template.")
    section = boundaries[0]
    fields = re.split(r"^- (Q[12]|Reviewer): *", section, flags=re.MULTILINE)
    if sorted(fields[1::2]) != ["Q1", "Q2", "Reviewer"]:
        raise ValueError("Use one Q1, Q2 and Reviewer line from the PR template.")
    entries = dict(zip(fields[1::2], fields[2::2], strict=True))
    for question in ("Q1", "Q2"):
        answer = re.match(r"(yes|no) *\| *([^\r\n]*)", entries[question], re.IGNORECASE)
        if not answer:
            raise ValueError(f"{question} needs a yes/no answer in the PR template format.")
        if answer[1].lower() == "yes":
            raise ValueError(f"{question} is yes. Correct the language boundary before merging.")
        evidence = answer[2].strip().lower()
        if not evidence or evidence.startswith("<") or evidence in {"n/a", "none", "tbd", "-"}:
            raise ValueError(f"{question} needs evidence on the answer line.")
        if question == "Q1" and collector_changes and evidence == "no collector source changed.":
            raise ValueError("Q1 needs evidence for the collector source changes listed above.")
    missing = sorted({where for _, where, _ in decisions if f"`{where}`" not in entries["Q2"]})
    if missing:
        raise ValueError(f"Name these lines in Q2 with evidence: {', '.join(missing)}")
    reviewer = re.match(
        r"([^<|\r\n]+?) *\| *([0-9a-f]{40}) *\| *Q1: *(yes|no) *\| *Q2: *(yes|no) *\r?$",
        entries["Reviewer"],
        flags=re.IGNORECASE | re.MULTILINE,
    )
    if not reviewer or not reviewer[1].strip():
        raise ValueError("Record the independent reviewer, reviewed commit and both answers.")
    if reviewer[2].lower() != head:
        raise ValueError("The reviewed commit must be the current PR head.")
    if "yes" in (reviewer[3].lower(), reviewer[4].lower()):
        raise ValueError("Reviewer answered yes. Correct the language boundary before merging.")


def source_diff(base: str, head: str) -> str:
    options = (
        "--no-renames --no-ext-diff --no-textconv --no-color --text"
        " --src-prefix=a/ --dst-prefix=b/ --unified=0 --inter-hunk-context=0"
    ).split()
    return subprocess.check_output(
        ["git", "-c", "core.quotePath=false", "diff", *options, base, head, "--", "src"],
        encoding="utf-8",
        errors="replace",
    )


def main() -> None:
    try:
        api, repo, number, token = (
            os.environ[key]
            for key in ("GITHUB_API_URL", "GITHUB_REPOSITORY", "PR_NUMBER", "GH_TOKEN")
        )
        if not token:
            raise ValueError("Missing GH_TOKEN. Check the job token and pull-requests read access.")
        request = Request(
            f"{api}/repos/{repo}/pulls/{number}", headers={"Authorization": f"Bearer {token}"}
        )
        with urlopen(request, timeout=20) as response:
            pr = json.load(response)
        head = os.environ["PR_HEAD"]
        if pr["head"]["sha"] != head:
            raise ValueError("The pull request head changed. Run the gate on the current head.")
        check(pr["body"] or "", head, source_diff("HEAD^1", "HEAD"))
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Language boundary: {error}") from None


if __name__ == "__main__":
    main()
