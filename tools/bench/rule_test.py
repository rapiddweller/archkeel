# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check forbidden dependencies on pinned code: python3.13 -I tools/bench/rule_test.py CORE.

Sort by a fixed digest of the paths. Keep up to three edges per Python project.
Keep every edge in Immer. Fill both budgets from the pairs with no reference edge.
For fd, use every pair between the direct children of the binary root. No core
verdict affects selection.

Use --record NODE_MODULES CARGO_REGISTRY to regenerate the reference. Install
TypeScript 6.0.3 outside the projects. Populate the registry with cargo fetch
--locked. Put Pyrefly 1.5.3, scip 0.10.0 and Rust 1.100.0 on PATH. Use Python
3.13 and rust-src. Rust SCIP covers Linux and Windows with default features.
Python follows named re-exports. The reference does not cover every build or runtime.
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import itertools
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
from collections import Counter
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.bench.session import Sampler  # noqa: E402


class Project(NamedTuple):
    repo: str
    commit: str
    language: str
    package: str
    budget: int

    @property
    def name(self) -> str:
        return self.repo.split("/")[1]


PROJECTS = (
    Project("pallets/flask", "49943b5a94413a530761350f04e896f76e8d620e", "python", "src/flask", 12),
    Project(
        "psf/requests", "76dfda3dbbe33933fa68700320ad889a3b97aa6a", "python", "src/requests", 12
    ),
    Project("pallets/click", "934813e4d421071a1b3db3973c02fe2721359a6e", "python", "src/click", 12),
    Project("fastapi/fastapi", "913c68062c8990ea2c00d856d81b7e2383485155", "python", "fastapi", 12),
    Project("django/django", "bb4be85f88aa6535bcebf2cf2f7ea5661d8b45b5", "python", "django", 12),
    Project("encode/httpx", "e347fb5e93b91f7cf63a575f595f33db8d90fe20", "python", "httpx", 12),
    Project(
        "sqlalchemy/sqlalchemy",
        "2f22510e534e46d6260074955fa6bbc3701dcf80",
        "python",
        "lib/sqlalchemy",
        12,
    ),
    Project("immerjs/immer", "f7ed8c8f61d4bff2b91ad4876dcd36b4514ed8bc", "typescript", "src", 182),
    Project("sharkdp/fd", "d5e53849ce96ee1dd8a9a8daa50942bc820d7811", "rust", "src", 240),
)
REFERENCE = Path(__file__).with_suffix(".json")
SEED = 4107
STATUSES = ("FAIL", "UNKNOWN", "PASS")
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


def checkout(project, work, env):
    root = work / "source"
    root.mkdir()
    run(["git", "init", "-q", "--template="], root, env)
    url = f"https://github.com/{project.repo}.git"
    run(["git", "fetch", "-q", "--depth=1", "--no-tags", url, project.commit], root, env)
    archive = work / "source.tar"
    run(["git", "archive", "-o", archive, project.commit], root, env)
    with tarfile.open(archive) as source:
        files = [
            entry for entry in source if entry.isfile() and ".cargo" not in Path(entry.name).parts
        ]
        source.extractall(root, members=files, filter="data")
    run(["git", "read-tree", project.commit], root, env)
    run(["git", "update-ref", "HEAD", project.commit], root, env)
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
    exports = {}

    def imports(path, node):
        if isinstance(node, ast.Import):
            return [
                (alias.name, "", alias.asname or alias.name.split(".")[0]) for alias in node.names
            ]
        if not isinstance(node, ast.ImportFrom):
            return []
        module = python_module(project, path).split(".")
        drop = node.level - path.endswith("/__init__.py")
        parent = ".".join(module[: len(module) - drop]) if node.level else ""
        base = ".".join(part for part in (parent, node.module) if part)
        return [(base, alias.name, alias.asname or alias.name) for alias in node.names]

    for path, tree in trees.items():
        exports[python_module(project, path)] = {
            name: (base, member) for node in tree.body for base, member, name in imports(path, node)
        }

    def origins(module, member):
        seen = set()
        while (module, member) not in seen:
            seen.add((module, member))
            if module in modules:
                yield modules[module]
            child = f"{module}.{member}"
            if child in modules:
                yield modules[child]
            if member not in exports.get(module, {}):
                break
            module, member = exports[module][member]

    return [
        (path, target, node.lineno)
        for path, tree in trees.items()
        for node in ast.walk(tree)
        for base, member, _ in imports(path, node)
        for target in origins(base, member)
    ]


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
const sites = [];
for (const file of files) {
  const source = program.getSourceFile(file);
  if (!source || source.parseDiagnostics.length) throw Error(`Cannot read ${file}`);
  function targets(node) {
    let symbol = checker.getSymbolAtLocation(node);
    if (symbol?.flags & ts.SymbolFlags.Alias) symbol = checker.getAliasedSymbol(symbol);
    for (const declared of symbol?.declarations ?? []) {
      const target = relative(process.cwd(), declared.getSourceFile().fileName);
      const {line} = source.getLineAndCharacterOfPosition(node.getStart());
      if (files.includes(target)) sites.push([file, target, line + 1]);
    }
  }
  function visit(node) {
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier) {
      targets(node.moduleSpecifier);
    }
    if (ts.isImportSpecifier(node) || ts.isExportSpecifier(node) || ts.isImportClause(node)) {
      if (node.name) targets(node.name);
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
}
console.log(JSON.stringify({version: ts.version, sites}));
"""


def rust_sites(root, env, files):
    sites, covered = [], set()
    config = root.parent / "rust-analyzer.json"
    index = root.parent / "index.scip"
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
                    sites.append((file, target_file, site["range"][0] + 1))
    if covered != set(files):
        raise ValueError(f"Rust files missing from SCIP: {set(files) - covered}")
    return sites


def sample(project, files, sites):
    first = {}
    for source, target, line in sorted(sites):
        first.setdefault((source, target), line)
    if project.language == "rust":
        files = [
            file
            for file in files
            if (Path(file).parent == Path("src") and file != "src/main.rs")
            or Path(file).match("src/*/mod.rs")
        ]
    if project.language == "python":
        files = [
            file
            for file in files
            if not {"test", "tests", "testing"} & set(Path(file).parts)
            and not Path(file).name.startswith("test_")
        ]
    pairs = [(*pair, first.get(pair, 0)) for pair in itertools.permutations(files, 2)]
    if project.language != "rust":
        pairs.sort(key=lambda row: hashlib.sha256(f"{SEED}:{row[0]}:{row[1]}".encode()).digest())
        known = [row for row in pairs if row[2]]
        if project.language == "python":
            known = known[:3]
        pairs = known + [row for row in pairs if not row[2]][: project.budget - len(known)]
    return sorted(pairs)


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


def scan(core, project, root, env, pairs):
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
            "include_type_checking": True,
            "provenance": ["reference.md"],
            "decided_by": "architect",
            "rationale": "Check the written dependency between these modules.",
        }
        for source, target, _ in pairs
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


def count(project, pairs, frame, counts, causes):
    wrong = 0
    gaps = {gap["id"]: gap["reason"] for gap in frame.get("collection_gaps", ())}
    for source, target, line in pairs:
        rule = rule_id(source, target)
        _, status = frame["rules"][rule]
        if status not in STATUSES:
            raise ValueError(f"{project.name}: unexpected verdict for {rule}: {status}")
        counts[bool(line), status] += 1
        if status == "UNKNOWN":
            holds = frame.get("rule_holds", {}).get(rule, ())
            reasons = {
                gaps.get(gap, hold["reason"]).split(": ", 1)[0]
                for hold in holds
                for gap in hold["gap_ids"] or [None]
            }
            causes.update(reasons or {"No cause reported"})
        if status == ("PASS" if line else "FAIL"):
            places = [
                frame["locations"][site]
                for row in frame.get("details", {}).get(rule, ())
                for site in row["evidence"]
                if site in frame.get("locations", {})
            ]
            where = ", ".join(f"{place['path']}:{place['line']}" for place in places)
            if line:
                where = f"{source}:{line}"
            print(f"Wrong {status}: {project.name}: {rule} ({where or 'no site reported'})")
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
    if args.record:
        modules, registry = (path.resolve() for path in args.record)
        reference = {"projects": {}, "readers": {"Python": sys.version.split()[0]}}
    else:
        reference = json.loads(REFERENCE.read_bytes())
    counts = {p.language: Counter() for p in PROJECTS}
    causes = {p.language: Counter() for p in PROJECTS}
    seconds, memory = Counter(), Counter()
    wrong = 0
    for project in PROJECTS:
        language = project.language
        with tempfile.TemporaryDirectory(prefix=f"rule-test-{project.name}-") as directory:
            work = Path(directory)
            env = environment(work)
            root = checkout(project, work, env)
            print(f"{project.name} {project.commit}", file=sys.stderr, flush=True)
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
                    sites = python_imports(project, trees)
                    sites.extend(pyrefly_calls(project, root, env, trees))
                elif language == "typescript":
                    reader = work / "reader.mjs"
                    reader.write_text(TYPESCRIPT)
                    report = json.loads(run(["node", reader, modules, *files], root, env))
                    versions["TypeScript"] = report["version"]
                    sites = report["sites"]
                else:
                    shutil.copytree(registry, work / "cargo" / "registry")
                    for reader in ("rust-analyzer", "scip"):
                        versions[reader] = run([reader, "--version"], root, env).strip()
                    versions["Rust targets"] = RUST_TARGETS
                    sites = rust_sites(root, env, files)
                reference["projects"][project.name] = {
                    "commit": project.commit,
                    "pairs": sample(project, files, sites),
                }
            else:
                expected = reference["projects"][project.name]
                pairs = expected["pairs"]
                if expected["commit"] != project.commit or len(pairs) != project.budget:
                    raise ValueError(f"{project.name}: reference pin or rule count changed")
                frame, elapsed, peak = scan(args.core.resolve(), project, root, env, pairs)
                wrong += count(project, pairs, frame, counts[language], causes[language])
                seconds[language] += elapsed
                memory[language] = max(memory[language], peak)
    if args.record:
        REFERENCE.write_text(json.dumps(reference, indent=1, sort_keys=True) + "\n")
    else:
        print("| Language | Dependency | FAIL | UNKNOWN | PASS | Core seconds | Peak MiB |")
        print("|---|---|---:|---:|---:|---:|---:|")
        for language in counts:
            for exists in (True, False):
                cells = " | ".join(str(counts[language][exists, status]) for status in STATUSES)
                print(
                    f"| {language} | {'exists' if exists else 'does not exist'} | {cells} | "
                    f"{seconds[language]:.2f} | {memory[language] / 2**20:.1f} |"
                )
            print(
                f"{language} UNKNOWN causes (rules per cause): {causes[language].most_common()}",
                file=sys.stderr,
            )
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
