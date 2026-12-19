# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Rust store data for proposal tests."""

import json
import shutil
import sqlite3
import subprocess
from pathlib import Path
from typing import Any

from corpus_support import commit_tree

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.publish.current_store import current_store

CORE_MODULE = "native.archkeel_core.scan"
EVAL_MODULE = "native.archkeel_eval.run"
# module name -> (source file, owner as the Core attributes it: the display name of a component)
MODULES: dict[str, tuple[str, str | None]] = {
    CORE_MODULE: ("native/core/src/scan.rs", "core"),
    "native.archkeel_core": ("native/core/src/lib.rs", "core"),
    EVAL_MODULE: ("native/eval/src/run.rs", "eval"),
    "native.archkeel_eval": ("native/eval/src/lib.rs", "eval"),
    "native.archkeel_eval.other": ("native/eval/src/other.rs", "eval"),
    "other.package.mod": ("elsewhere/mod.rs", None),
}
PROVEN = f"{EVAL_MODULE}.decide_system"


def _function(name: str, module: str, **extra: Any) -> dict[str, Any]:
    return {
        "id": f"{module}.{name}",
        "module": module,
        "kind": "function",
        "display_name": name,
        "qualified_name": f"{module}.{name}",
        "evidence_ids": [f"D-{name}"],
        "visibility_detail": {"basis": "declared", "kind": "public", "spelling": "pub"},
        "parameters": [],
        "signature_complete": True,
        "returns": "bool",
        "language": "rust",
    } | extra


def _import(
    symbol: str | None,
    *,
    resolution: str = "local",
    source: str = CORE_MODULE,
    target: str = "native.archkeel_eval",
    chain: list[str] | None = None,
    complete: bool = False,
) -> dict[str, Any]:
    """An import site as the collector publishes it: the door is the crate root."""
    return {
        "id": f"import-{source}-{symbol}-{resolution}-{target}",
        "source_module": source,
        "target_module": target,
        "symbol": symbol,
        "specifier": f"archkeel_eval::{symbol}",
        "reexport_chain": [f"{target}.{symbol}"] if chain is None else chain,
        "route_complete": complete,
        "resolution": resolution,
        "evidence_ids": ["C-1"],
    }


def _repo(root: Path, crates: tuple[str, ...] = ("core", "eval", "orphan")) -> Path:
    root.mkdir(parents=True)
    (root / "native").mkdir()
    members = ", ".join(f'"{name}"' for name in crates)
    (root / "native/Cargo.toml").write_text(f"[workspace]\nmembers = [{members}]\n")
    for name in crates:
        source = root / "native" / name / "src"
        source.mkdir(parents=True)
        # Cargo requires a target even for the crate with no attributed modules.
        (source / "lib.rs").touch()
        (root / "native" / name / "Cargo.toml").write_text(
            f'[package]\nname = "archkeel-{name}"\nversion = "0.0.0"\nedition = "2021"\n'
        )
    for path, _ in MODULES.values():
        if not path.startswith("native/") or path.split("/")[1] in crates:
            (root / path).parent.mkdir(exist_ok=True)
            (root / path).write_text(f"// {path}\n")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    return root


def _snapshot(
    repo: Path,
    symbols: list[dict[str, Any]],
    imports: list[dict[str, Any]],
    components: tuple[str, ...] = ("core", "eval", "orphan"),
) -> Path:
    """Use Rust for the file list and identity. Plant exact import and ownership cases."""
    (repo / "archkeel.toml").write_text(
        "[scan]\nlanguage='rust'\nroots=['native']\nnamespace='native'\n"
    )
    (repo / ".archkeel.json").write_text(
        '{"schema":"archkeel-contract-6","id":"app","responsibilities":["test"]}'
    )
    (repo / "native/core/src/lib.rs").write_text("pub mod scan;")
    (repo / "native/eval/src/lib.rs").write_text("pub mod run; pub mod other;")
    commit_tree(repo)
    store = current_store(ProjectRoot.of(repo, None), discovery=False, cache=repo.parent / "cache")
    path = repo.parent / "snapshot.sqlite3"
    shutil.copyfile(store.base_path, path)
    with sqlite3.connect(path) as db:
        db.execute("DELETE FROM element WHERE kind='component'")
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [(name, name) for name in components],
        )
        for name, (_, owner) in MODULES.items():
            if owner:
                changed = db.execute(
                    "UPDATE element SET parent=? WHERE kind='module' AND name=?", (owner, name)
                )
                assert changed.rowcount == 1, name
        for symbol in symbols:
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?,?)",
                (
                    symbol["id"],
                    symbol["qualified_name"],
                    symbol["kind"],
                    symbol["module"],
                    json.dumps(symbol),
                ),
            )
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) "
            "SELECT -1,'C-1',file_id,7 FROM source_file WHERE path='native/core/src/lib.rs'"
        )
        for site in imports:
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,body) "
                "VALUES (?,?,?,'import_site',?,?)",
                (
                    site["id"],
                    site["source_module"],
                    site["target_module"],
                    site["resolution"],
                    json.dumps(site),
                ),
            )
            db.execute(
                "INSERT INTO relation_evidence(relation_id,seq,loc_id) VALUES (?,0,-1)",
                (site["id"],),
            )
    return path
