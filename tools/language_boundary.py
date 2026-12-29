"""Check PR attestations and visible language decisions, not compiler semantics.

Enforcement boundary (three distinct mechanisms):
1. Deterministic static blocking (this tool): obvious language/extension/identity decisions
   and simple same-file constant indirection in Eval, Model, and Report (`--code-only` and PR gate).
2. Mandatory human/agent review (Q1-Q4 + Tool/Replay): semantic completeness, custom parsing
   inside collectors, cross-file indirection, and rebuilt type rules with no language marker.
3. Executable architectural regression: ArchKeel self-check contracts, provider probes, and
   targeted unit/E2E counterexamples.
"""

import json
import os
import re
import subprocess
from collections import Counter
from pathlib import PurePosixPath
from urllib.request import Request, urlopen

COLLECTION = re.compile(r"src/engine/collection/((?:collectors/)?[^/]+)/")
NO_IDENTITY_READ = {"src/engine/eval", "src/engine/model"}
BLOCKED = {"src/engine/eval", "src/engine/model", "src/engine/report"}
IDENTITY_READ = re.compile(
    r"(?:\.|::)\s*(?:display_name|language_name|profile_name|ecosystem|language|profile)\s*\("
    r"|\b(?:Language|Profile)::"
)
EXTENSION_CALL = re.compile(r"\.extension\s*\(")
SOURCE = {".rs", ".py", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"}
LANGUAGE = re.compile(
    r"(?i)(?:\b|(?<=_))(?:python|typescript|javascript|kotlin|dart|java|rust)(?:\b|_|(?=(?-i:[A-Z])))"
    r"""|(?:\.|['"])(?:rs|py[iw]?|tsx?|[cm]ts|jsx?|[cm]js|java|kts?|dart)\b"""
    r"|__(?:init|all|main)__|\b(?:rustc|pyrefly|tsconfig|pubspec|cargo|pyproject|gradle|maven)\b"
    r"|\b(?:Cargo\.toml|package\.json|pom\.xml)\b"
    r"""|(?:starts_with|startswith|startsWith|strip_prefix)\(\s*['"]_"""
)
DECISION = re.compile(
    r"\b(?:if|elif|match|matches|case|ends_with|endswith|endsWith|starts_with|startswith|"
    r"startsWith|strip_prefix|strip_suffix|extension|switch)\b|\.(?:suffix|contains|has)\b|=>|===?|!==?"
)
BINDING = re.compile(
    r"^(?:pub(?:\([^)]*\))?\s+)?(?:const|static|let|var|export\s+const|final)\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\b"
    r"|^([A-Za-z_][A-Za-z0-9_]*)\s*(?::[^=]+)?="
)


def _binding_name(code: str) -> str | None:
    if not LANGUAGE.search(code):
        return None
    match = BINDING.match(code)
    if not match:
        return None
    name = match.group(1) or match.group(2)
    return name if name and len(name) >= 3 else None


def diff_evidence(
    patch: str, *, commit_range: str = "HEAD^1..HEAD^2"
) -> tuple[dict[str, set[str]], list[tuple[str, str, str]]]:
    """Return collector changes and added candidates, with locations in the checked merge."""
    changes: dict[str, set[str]] = {}
    added: list[tuple[str, str, str]] = []
    removed: Counter[tuple[str, str]] = Counter()
    # Two-pass per file keeps pure downward/upward moves symmetric without variable resolution.
    file_entries: dict[str, list[tuple[bool, int, str, str]]] = {}
    added_bindings: dict[str, set[str]] = {}
    removed_bindings: dict[str, set[str]] = {}
    path = ""
    in_hunk = False
    additions = 0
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
            source = PurePosixPath(path)
            if source.suffix not in SOURCE or "tests" in source.parts:
                continue
            area_match = COLLECTION.match(path)
            if area_match and is_addition:
                additions += 1
            if not code or code.startswith("//"):
                continue
            if area_match:
                area = area_match[1]
                location = f"{path}:{number}"
                print(f"{location} {line[0]} {code}")
                changes.setdefault(area, set()).add(location)
                if area.startswith("collectors/"):
                    continue
            if "generated" in source.parts:
                continue
            if path.startswith("src/studio/") and path.endswith("-validate.ts"):
                continue  # Generated schema validators repeat the schema and the validator runtime.
            if code.startswith(("# ", "/*", "*", "#[derive")):
                continue
            depth = 3 if path.startswith("src/engine/") else 2
            area = "/".join(source.parts[:depth])
            if name := _binding_name(code):
                target = added_bindings if is_addition else removed_bindings
                target.setdefault(path, set()).add(name)
            file_entries.setdefault(path, []).append((is_addition, number, area, code))
    for file_path, entries in file_entries.items():
        add_syms = added_bindings.get(file_path, ())
        rem_syms = removed_bindings.get(file_path, ())
        for is_addition, number, area, code in entries:
            syms = add_syms if is_addition else rem_syms
            indirect_lang = any(re.search(rf"\b{re.escape(sym)}\b", code) for sym in syms)
            identity_hit = bool(IDENTITY_READ.search(code))
            lang_decision = bool(DECISION.search(code)) and (
                bool(LANGUAGE.search(code)) or indirect_lang or identity_hit
            )
            if (
                (area in NO_IDENTITY_READ and identity_hit)
                or (area in BLOCKED and EXTENSION_CALL.search(code))
                or lang_decision
            ):
                if is_addition:
                    added.append((area, f"{file_path}:{number}", code))
                else:
                    removed[area, code] += 1
    # A move within one area changes a location. A move into a new area changes its responsibility.
    new_decisions = []
    for area, location, code in added:
        if removed[area, code]:
            removed[area, code] -= 1
        else:
            new_decisions.append((area, location, code))
    if additions > 150:
        commits = subprocess.check_output(["git", "log", "--format=%B", commit_range])
        if not re.search(rb"(?m)^Scout: #[1-9][0-9]*[ \t]*$", commits):
            raise ValueError(
                "Over 150 added Collection lines. Cite Scout: #<issue> on a PR commit."
            )
    return changes, new_decisions


def check_probe(value: str) -> None:
    match = re.fullmatch(r"(`[^`]+`|[^\s`]+)\s+(.+)", value)
    if not match:
        raise ValueError("Tool observation needs probe-path:line followed by the result.")
    location, result = match.groups()
    path, _, line = location.strip("`").rpartition(":")
    if not re.fullmatch("[1-9][0-9]*", line) or not path or path.startswith("<"):
        raise ValueError("Tool observation needs probe-path:line followed by the result.")
    if not evidence(result):
        raise ValueError("Tool observation needs a result.")
    # Read a regular blob in the tested merge, never a worktree file or a symlink.
    entry = subprocess.check_output(["git", "ls-tree", "-z", "HEAD", "--", f":(literal){path}"])
    meta, _, name = entry.partition(b"\t")
    if name != path.encode() + b"\0" or not meta.startswith(b"100"):
        raise ValueError(f"Unknown probe file: {path}")
    blob = subprocess.check_output(["git", "cat-file", "blob", meta.split()[2].decode()])
    lines = blob.split(b"\n")
    if b"\0" in blob or int(line) > len(lines) or not lines[int(line) - 1].strip():
        raise ValueError(f"Unknown probe line: {location}")


def evidence(value: str) -> bool:
    text = value.strip().strip("`").strip().lower()
    return bool(text) and not text.startswith("<") and text not in {"none", "tbd", "n/a", "-"}


def require_tool_evidence(section: str, changes: dict[str, set[str]]) -> None:
    """Check links to the diff. The independent reviewer must reproduce the observation."""
    remaining = set(changes)
    for line in section.splitlines():
        if not line.startswith("- Tool:"):
            continue
        fields = [part.strip() for part in line.removeprefix("- Tool:").split(" | ")]
        if len(fields) != 4 or not all(map(evidence, fields)):
            raise ValueError("Tool needs a changed location, provider, observation and action.")
        check_probe(fields[2])
        location = fields[0].strip("`")
        area = next((name for name, lines in changes.items() if location in lines), None)
        if area is None:
            raise ValueError(f"Tool must cite a changed collection line: {location}")
        remaining.discard(area)
    if remaining:
        raise ValueError(f"Missing Tool evidence for: {', '.join(sorted(remaining))}")


def check_code(
    patch: str, *, commit_range: str = "HEAD^1..HEAD^2"
) -> tuple[dict[str, set[str]], list[tuple[str, str, str]]]:
    """Run code-only language boundary checks for early draft feedback without PR text."""
    collector_changes, decisions = diff_evidence(patch, commit_range=commit_range)
    for _, location, code in decisions:
        print(f"{location}: {code}")
    if any(area in BLOCKED for area, _, _ in decisions):
        raise ValueError("Move new language decisions out of Eval and Model. See the lines above.")
    return collector_changes, decisions


def check(body: str, patch: str, *, head: str = "HEAD") -> None:
    collector_changes, decisions = check_code(patch)

    text = re.sub(r"<!--.*?(?:-->|$)", "", body, flags=re.DOTALL)
    boundaries = re.findall(
        r"^## Language boundary[ \t]*\r?\n(.*?)(?=^#{1,2} |\Z)", text, re.MULTILINE | re.DOTALL
    )
    if len(boundaries) != 1:
        raise ValueError("Add one ## Language boundary section from the PR template.")
    section = boundaries[0]
    answers = re.sub(r"^- (?:Tool|Replay):.*$", "", section, flags=re.MULTILINE)
    fields = re.split(r"^- (Q[1-4]): *", answers, flags=re.MULTILINE)
    if sorted(fields[1::2]) != ["Q1", "Q2", "Q3", "Q4"]:
        raise ValueError("Use one Q1, Q2, Q3 and Q4 line from the PR template.")
    entries = dict(zip(fields[1::2], fields[2::2], strict=True))
    for question in entries:
        answer = re.match(r"(yes|no) *\| *([^\r\n]*)", entries[question], re.IGNORECASE)
        if not answer:
            raise ValueError(f"{question} needs a yes/no answer in the PR template format.")
        expected = "yes" if question == "Q4" else "no"
        if answer[1].lower() != expected:
            raise ValueError(
                f"{question} is {answer[1].lower()}. Correct the boundary before merging."
            )
        reason = answer[2].strip()
        if not evidence(reason):
            raise ValueError(f"{question} needs evidence on the answer line.")
        if (
            question == "Q1"
            and collector_changes
            and reason.lower() == "no collector source changed."
        ):
            raise ValueError("Q1 needs evidence for the collector source changes listed above.")
    require_tool_evidence(section, collector_changes)
    missing = sorted({where for _, where, _ in decisions if f"`{where}`" not in entries["Q2"]})
    if missing:
        raise ValueError(f"Name these lines in Q2 with evidence: {', '.join(missing)}")

    if collector_changes:
        replay = re.findall(r"^- Replay: (.+)$", section, re.MULTILINE)
        if len(replay) != 1 or not replay[0].startswith(f"{head} | "):
            raise ValueError("Replay needs the current PR head and counter-example result.")
        check_probe(replay[0].split(" | ", 1)[1])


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


def main(argv: list[str] | None = None) -> None:
    import sys

    args = sys.argv[1:] if argv is None else argv
    code_only = "--code-only" in args
    try:
        if code_only:
            base = os.environ.get("PR_BASE", "HEAD^1")
            check_code(source_diff(base, "HEAD"), commit_range=f"{base}..HEAD")
            return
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
        check(pr["body"] or "", source_diff("HEAD^1", "HEAD"), head=head)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Language boundary: {error}") from None


if __name__ == "__main__":
    main()
