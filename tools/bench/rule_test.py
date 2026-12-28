# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check forbidden dependencies on pinned code: python3.13 -I tools/bench/rule_test.py CORE.

Check 506 pinned pairs. Rerun pairs with a re-export chain in indirect mode.
A call-only link expects UNKNOWN. An empty reference is not proof of absence.

Use --record NODE_MODULES CARGO_REGISTRY with the recorded reader versions,
Python 3.13, rust-src and a registry populated by cargo fetch --locked.
"""

import argparse
import ast
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
from collections import Counter, defaultdict
from importlib.metadata import version
from importlib.util import resolve_name
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.bench.member_cases import check_members  # noqa: E402
from tools.bench.session import Sampler  # noqa: E402


class Project(NamedTuple):
    repo: str
    language: str
    package: str
    budget: int

    @property
    def name(self) -> str:
        return self.repo.split("/")[1]


PROJECTS = (
    Project("pallets/flask", "python", "src/flask", 12),
    Project("psf/requests", "python", "src/requests", 12),
    Project("pallets/click", "python", "src/click", 12),
    Project("fastapi/fastapi", "python", "fastapi", 12),
    Project("django/django", "python", "django", 12),
    Project("encode/httpx", "python", "httpx", 12),
    Project("sqlalchemy/sqlalchemy", "python", "lib/sqlalchemy", 12),
    Project("immerjs/immer", "typescript", "src", 182),
    Project("sharkdp/fd", "rust", "src", 240),
)
REFERENCE = Path(__file__).with_suffix(".json")
STATUSES = ("FAIL", "UNKNOWN", "PASS")
EXPECTED = {"import": "FAIL", "call": "UNKNOWN", "chain": "PASS", "no edge": "PASS"}
RUST_TARGETS = ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc")
SCIP_DEFINITION = 1


def environment(work: Path) -> dict[str, str]:
    return {
        "PATH": os.pathsep.join(p for p in os.get_exec_path() if Path(p).is_absolute()),
        "HOME": str(work),
        "RUSTUP_HOME": str(Path.home() / ".rustup"),
        "CARGO_HOME": str(work / "cargo"),
        "CARGO_NET_OFFLINE": "true",
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_TERMINAL_PROMPT": "0",
    }


def run(command, root, env, exits=(0,), **kwargs):
    done = subprocess.run(
        command, cwd=root, env=env, timeout=300, capture_output=True, text=True, **kwargs
    )
    if done.returncode not in exits:
        raise ValueError(f"{command[0]} exited {done.returncode}: {done.stderr[-1500:]}")
    return done.stdout


def checkout(project, commit, work, env):
    root = work / "source"
    root.mkdir()
    run(["git", "init", "-q", "--template="], root, env)
    url = f"https://github.com/{project.repo}.git"
    run(["git", "fetch", "-q", "--depth=1", "--no-tags", url, commit], root, env)
    if run(["git", "rev-parse", "FETCH_HEAD"], root, env).strip() != commit:
        raise ValueError(f"{project.name}: reference must pin a full commit ID")
    archive = work / "source.tar"
    run(["git", "archive", "-o", archive, commit], root, env)
    with tarfile.open(archive) as source:
        files = [
            entry for entry in source if entry.isfile() and ".cargo" not in Path(entry.name).parts
        ]
        source.extractall(root, members=files, filter="data")
    run(["git", "read-tree", commit], root, env)
    run(["git", "update-ref", "HEAD", commit], root, env)
    return root


def source_files(project, root):
    suffix = {"python": ".py", "typescript": ".ts", "rust": ".rs"}[project.language]
    return sorted(
        path.relative_to(root).as_posix()
        for path in (root / project.package).rglob(f"*{suffix}")
        if not path.name.endswith(".d.ts")
    )


def python_module(project, file):
    parts = Path(file).relative_to(Path(project.package).parent).with_suffix("").parts
    return ".".join(parts[:-1] if parts[-1] == "__init__" else parts)


def python_imports(project, trees):
    modules = {python_module(project, path): path for path in trees}
    for path, tree in trees.items():
        module = python_module(project, path)
        package = module if path.endswith("/__init__.py") else module.rpartition(".")[0]
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                names = [name.name for name in node.names]
            elif isinstance(node, ast.ImportFrom):
                base = resolve_name("." * node.level + (node.module or ""), package)
                children = [f"{base}.{name.name}" for name in node.names]
                names = [child if child in modules else base for child in children]
            else:
                continue
            for name in names:
                if name in modules and modules[name] != path:
                    yield path, modules[name], node.lineno, node.end_lineno


def pyrefly_calls(project, root, env, trees):
    config = root.parent / "pyrefly.toml"
    report = root.parent / "pyrefly"
    search_path = root / Path(project.package).parent
    config.write_text(
        'check-unannotated-defs = true\ninfer-return-types = "checked"\n'
        f"search-path = {json.dumps([str(search_path)])}\n"
        f"project-includes = {json.dumps([str(root / project.package / '**/*.py')])}\n"
    )
    command = ["pyrefly", "check", "--config", config, "--skip-interpreter-query", "--threads", "2"]
    command += ["--report-pysa", report, "--report-pysa-format", "json"]
    command += ["--output", os.devnull]
    run(command, root, env, exits=(0, 1))
    paths = {}
    for path in (report / "definitions").glob("*.json"):
        row = json.loads(path.read_bytes())
        file = row["source_path"].get("FileSystem", "").removeprefix(f"{root}/")
        if file in trees:
            paths[row["module_id"]] = file
    if set(paths.values()) != trees.keys():
        raise ValueError(f"{project.name}: Pyrefly did not report every source file")
    sites = []
    for path in (report / "call_graphs").glob("*.json"):
        row = json.loads(path.read_bytes())
        if (file := paths.get(row["module_id"])) is None:
            continue
        written = {
            f"{n.lineno}:{n.col_offset + 1}-{n.end_lineno}:{n.end_col_offset + 1}": n.lineno
            for n in ast.walk(trees[file])
            if isinstance(n, ast.Call)
        }
        for graph in row["call_graphs"].values():
            for span, expression in graph.items():
                if span not in written or "Call" not in expression:
                    continue
                for field in ("call_targets", "init_targets", "new_targets"):
                    for entry in expression["Call"].get(field, []):
                        target = entry["target"]
                        if isinstance(target, dict):
                            [symbol] = target.values()
                            if target_file := paths.get(symbol["module_id"]):
                                sites.append((file, target_file, written[span]))
    return sites


TYPESCRIPT = """
import { createRequire } from "node:module";
import { relative } from "node:path";
const require = createRequire(import.meta.url);
const ts = require(process.argv[2] + "/typescript");
const files = process.argv.slice(3);
const program = ts.createProgram(files, {
  target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext,
  moduleResolution: ts.ModuleResolutionKind.Bundler, types: []
});
const checker = program.getTypeChecker();
const imports = [], calls = [];
const fileOf = (decl) => decl && relative(process.cwd(), decl.getSourceFile().fileName);
for (const file of files) {
  const source = program.getSourceFile(file);
  if (!source || source.parseDiagnostics.length) throw Error(`Cannot read ${file}`);
  const line = (position) => source.getLineAndCharacterOfPosition(position).line + 1;
  function visit(node) {
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier) {
      const target = fileOf(checker.getSymbolAtLocation(node.moduleSpecifier)?.declarations?.[0]);
      if (files.includes(target)) {
        imports.push([file, target, line(node.getStart()), line(node.end)]);
      }
    }
    if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
      const target = fileOf(checker.getResolvedSignature(node)?.declaration);
      if (files.includes(target)) calls.push([file, target, line(node.getStart())]);
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
}
console.log(JSON.stringify({version: ts.version, imports, calls}));
"""


def rust_sites(root, env, files):
    from tree_sitter import Language, Parser, Query, QueryCursor
    from tree_sitter_rust import language

    rust = Language(language())
    query = Query(
        rust,
        """
    (scoped_identifier path: [(crate) (super) (self)] @scope name: (identifier) @name)
    (call_expression function: (_) @call)
    (macro_invocation macro: (_) @call)
    """,
    )
    parser = Parser(rust)
    paths = {}
    for file in files:
        parts = Path(file).relative_to("src").with_suffix("").parts
        paths[file] = parts[:-1] if parts[-1] in ("main", "mod") else parts
    modules = {path: file for file, path in paths.items()}
    imports, calls, callees, covered = [], [], defaultdict(list), set()
    for file in files:
        tree = parser.parse((root / file).read_bytes())
        module = paths[file]
        parents = {b"crate": (), b"self": module, b"super": module[:-1]}
        for _, capture in QueryCursor(query).matches(tree.root_node):
            if "call" in capture:
                callees[file].extend(capture["call"])
                continue
            scope, name = capture["scope"][0], capture["name"][0]
            target = modules.get((*parents[scope.text], name.text.decode()))
            if target and target != file:
                imports.append((file, target, scope.start_point.row + 1, name.end_point.row + 1))
    config, index = root.parent / "rust-analyzer.json", root.parent / "index.scip"
    for target in RUST_TARGETS:
        # SCIP attempts its build step even when the language server setting disables it.
        cargo = {
            "buildScripts": {"enable": False, "overrideCommand": ["/usr/bin/true"]},
            "cfgs": ["!test"],
            "target": target,
        }
        config.write_text(json.dumps({"cargo": cargo, "procMacro": {"enable": False}}))
        command = ["rust-analyzer", "scip", ".", "--config-path", config, "--output", index]
        command.append("--exclude-vendored-libraries")
        run(command, root, env)
        report = json.loads(run(["scip", "print", "--json", index], root, env))
        docs = {
            doc["relative_path"]: doc["occurrences"]
            for doc in report["documents"]
            if doc["relative_path"] in files
        }
        covered.update(docs)
        definitions = {
            site["symbol"]: file
            for file, occurrences in docs.items()
            for site in occurrences
            if site.get("symbol_roles", 0) & SCIP_DEFINITION
            and not site.get("symbol", "local ").startswith("local ")
        }
        for file, occurrences in docs.items():
            for site in occurrences:
                target_file = definitions.get(site.get("symbol"))
                if target_file and not site.get("symbol_roles", 0) & SCIP_DEFINITION:
                    position = tuple(site["range"][:2])
                    if any(node.start_point <= position < node.end_point for node in callees[file]):
                        calls.append((file, target_file, position[0] + 1))
    if covered != set(files):
        raise ValueError(f"Rust files missing from SCIP: {set(files) - covered}")
    return imports, calls


def classify(pairs, imports, calls):
    graph = defaultdict(list)
    for source, target, start, end in sorted(imports):
        graph[source].append((target, start, end))
    call_lines = {(source, target): line for source, target, line in sorted(calls, reverse=True)}

    def reaches(first, target):
        pending, seen = [first], {first}
        while pending:
            for child, _, _ in graph.get(pending.pop(), ()):
                if child == target:
                    return True
                if child not in seen:
                    seen.add(child)
                    pending.append(child)
        return False

    for source, target, witness, _ in pairs:
        outgoing = graph.get(source, ())
        if direct := next((start for dest, start, _ in outgoing if dest == target), 0):
            yield source, target, direct, "import"
        elif any(
            start <= witness <= end and reaches(dest, target) for dest, start, end in outgoing
        ):
            yield source, target, witness, "chain"
        elif call := call_lines.get((source, target)):
            yield source, target, call, "call"
        else:
            yield source, target, 0, "no edge"


def module(project, file):
    if project.language == "python":
        return python_module(project, file)
    if project.language == "typescript":
        return "immer." + file.replace(".", "_x2e_").replace("-", "_x2d_").replace("/", ".")
    leaf = Path(file)
    name = leaf.parent.name if leaf.name == "mod.rs" else leaf.stem
    return f"fd_find.fd_find.{name}"


def rule_id(source, target):
    return f"{source} must not depend on {target}"


def scan(core, project, root, env, pairs, is_indirect):
    scan_root = "." if project.language == "rust" else project.package
    namespace = "fd_find" if project.language == "rust" else project.name
    graph = "<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n```\n"
    (root / "reference.md").write_text(graph)
    config = (
        f'[scan]\nlanguage = "{project.language}"\nroots = ["{scan_root}"]\n'
        f'namespace = "{namespace}"\n'
    )
    if project.language == "python":
        config += 'python = "3.13"\n'
    (root / "archkeel.toml").write_text(config)
    rules = [
        {
            "id": rule_id(source, target),
            "kind": "forbidden_dependency",
            "source": module(project, source),
            "target": module(project, target),
            "source_match": "exact",
            "target_match": "exact",
            "indirect": is_indirect,
            "include_type_checking": True,
            "provenance": ["reference.md"],
            "decided_by": "architect",
            "rationale": "Check the written dependency between these modules.",
        }
        for source, target, _, _ in pairs
    ]
    contract = {"schema": "archkeel-contract-6", "id": project.name, "rules": rules}
    contract["responsibilities"] = ["Hold the modules in this rule test."]
    (root / ".archkeel.json").write_text(json.dumps(contract))
    request = dict(protocol="archkeel-core-scan-2", mode="verification", root=str(root))
    sampler = Sampler()
    started = time.monotonic()
    sampler.start()
    try:
        reply = run([core, "scan"], root, env, exits=(0, 3), input=json.dumps(request))
        elapsed = time.monotonic() - started
    finally:
        sampler.finish()
    frame = json.loads(reply)["frame"]
    if "rules" not in frame:
        raise ValueError(f"{project.name}: no verdict: {frame['reason']}")
    return frame, elapsed, sampler.peak_rss_bytes


def count(project, pairs, frame, counts, causes, is_indirect):
    wrong = 0
    mode = "indirect" if is_indirect else "direct"
    gaps = {gap["id"]: gap["reason"] for gap in frame.get("collection_gaps", ())}
    for source, target, line, kind in pairs:
        rule = rule_id(source, target)
        _, status = frame["rules"][rule]
        if status not in STATUSES:
            raise ValueError(f"{project.name}: unexpected verdict for {rule}: {status}")
        expected = "FAIL" if is_indirect else EXPECTED[kind]
        counts[mode, kind, status] += 1
        if not is_indirect and status == "UNKNOWN":
            reasons = {
                gaps.get(gap, hold["reason"]).split(": ", 1)[0]
                for hold in frame.get("rule_holds", {}).get(rule, ())
                for gap in hold["gap_ids"] or [None]
            }
            causes.update(sorted(reasons) or ["No cause reported"])
        if status not in (expected, "UNKNOWN"):
            where = f"{source}:{line}" if line else "no site reported"
            if not line and (details := frame.get("details", {}).get(rule)):
                sites = details[0]["evidence"]
                if sites and (place := frame.get("locations", {}).get(sites[0])):
                    where = f"{place['path']}:{place['line']}"
            label = "Unverified FAIL" if kind == "no edge" else f"Wrong {status}"
            print(
                f"{label} ({mode}, {kind}): {project.name}: {rule} ({where}; expected {expected})"
            )
            wrong += 1
    return wrong


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--record", type=Path, nargs=2, metavar=("NODE_MODULES", "CARGO_REGISTRY"))
    mode.add_argument("core", type=Path, nargs="?", help="path of the core to check")
    args = parser.parse_args()
    if not sys.flags.isolated or sys.version_info < (3, 12):
        parser.error("run with Python 3.12 or later and -I")
    reference = json.loads(REFERENCE.read_bytes())
    if args.record:
        modules, registry = (path.resolve() for path in args.record)
        reference["readers"] = {"Python": sys.version.split()[0]}
    counts = {p.language: Counter() for p in PROJECTS}
    causes = {language: Counter() for language in counts}
    seconds, memory = Counter(), Counter()
    wrong = 0
    for project in PROJECTS:
        language = project.language
        with tempfile.TemporaryDirectory(prefix=f"rule-test-{project.name}-") as directory:
            work = Path(directory)
            env = environment(work)
            expected = reference["projects"][project.name]
            pairs = expected["pairs"]
            if len(pairs) != project.budget:
                raise ValueError(f"{project.name}: reference rule count changed")
            root = checkout(project, expected["commit"], work, env)
            print(f"{project.name} {expected['commit']}", file=sys.stderr, flush=True)
            if args.record:
                versions = reference["readers"]
                files = source_files(project, root)
                if language == "python":
                    versions["Pyrefly"] = run(["pyrefly", "--version"], root, env).strip()
                    if versions["Pyrefly"] != "pyrefly 1.5.3":
                        raise ValueError(f"Unexpected Pyrefly: {versions['Pyrefly']}")
                    trees = {
                        file: ast.parse((root / file).read_bytes(), filename=file) for file in files
                    }
                    imports = python_imports(project, trees)
                    calls = pyrefly_calls(project, root, env, trees)
                elif language == "typescript":
                    reader = work / "reader.mjs"
                    reader.write_text(TYPESCRIPT)
                    report = json.loads(run(["node", reader, modules, *files], root, env))
                    versions["TypeScript"] = report["version"]
                    imports, calls = report["imports"], report["calls"]
                else:
                    shutil.copytree(registry, work / "cargo" / "registry")
                    for reader in ("rust-analyzer", "scip"):
                        versions[reader] = run([reader, "--version"], root, env).strip()
                    versions["Rust targets"] = RUST_TARGETS
                    versions.update({p: version(p) for p in ("tree-sitter", "tree-sitter-rust")})
                    imports, calls = rust_sites(root, env, files)
                expected["pairs"] = list(classify(pairs, imports, calls))
            else:
                chains = [pair for pair in pairs if pair[-1] == "chain"]
                for is_indirect, cases in ((False, pairs), (True, chains)):
                    if not cases:
                        continue
                    frame, elapsed, peak = scan(
                        args.core.resolve(), project, root, env, cases, is_indirect
                    )
                    wrong += count(
                        project, cases, frame, counts[language], causes[language], is_indirect
                    )
                    seconds[language, is_indirect] += elapsed
                    memory[language, is_indirect] = max(memory[language, is_indirect], peak)
    if args.record:
        REFERENCE.write_text(json.dumps(reference, indent=1, sort_keys=True) + "\n")
    else:
        wrong += check_members(args.core.resolve(), counts["python"], environment, run)
        print("| Language | Mode | Reference | FAIL | UNKNOWN | PASS | Core seconds | Peak MiB |")
        print("|---|---|---|---:|---:|---:|---:|---:|")
        for language in counts:
            print(
                f"{language} UNKNOWN causes (rules per cause): {causes[language].most_common(3)}",
                file=sys.stderr,
            )
            for mode, kind in sorted({key[:2] for key in counts[language]}):
                cells = " | ".join(str(counts[language][mode, kind, status]) for status in STATUSES)
                timing = language, mode == "indirect"
                print(
                    f"| {language} | {mode} | {kind} | {cells} | "
                    f"{seconds[timing]:.2f} | {memory[timing] / 2**20:.1f} |"
                )
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
