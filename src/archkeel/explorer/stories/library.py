# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Store view-spec stories and check each step against the selected snapshot."""

import hashlib
import json
import os
import sqlite3
import stat
import tempfile
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import NotRequired, TypedDict

from ...delivery.files import write_new_at
from ..query.dispatch import query
from ..snapshot.store import open_snapshot
from .evidence import StoryLocation, read_story_relation
from .external import ExternalRow, external_claim_rows
from .spec import (
    STORY_ID_PATTERN,
    StoryChapter,
    StorySnapshot,
    StorySpec,
    StoryStep,
    build_spec,
    validate_story_spec,
)

_LIMIT = 1_000_000


class _CheckedStep(TypedDict):
    node: str
    title: str | None
    note: str | None
    question: str | None
    text_status: str
    transition: str
    chapter: str | None
    external: list[ExternalRow]
    lane: str | None
    function: str
    defined_at: StoryLocation | None
    status: str
    reason: str
    evidence: list[StoryLocation]
    calls: list[dict[str, object]]


class _CheckedStory(TypedDict):
    id: str
    title: str
    chapters: list[StoryChapter]
    snapshot: str
    coverage: dict[str, object]
    rebound: bool
    steps: list[_CheckedStep]


class _SavedStory(TypedDict):
    id: str
    title: str
    steps: NotRequired[int]
    error: NotRequired[str]


def _checked_folder(root: Path, create: bool) -> Path | None:
    folder = root
    for name in (".archkeel", "stories"):
        folder = folder / name
        if folder.is_symlink():
            raise ValueError("story directory cannot be a link or junction")
        if create:
            folder.mkdir(exist_ok=True)
        if not folder.exists():
            return None
        if not folder.is_dir() or folder.resolve() != folder:
            raise ValueError("story directory cannot be a link or junction")
    return folder


@contextmanager
def _folder(root: Path, *, create: bool) -> Iterator[int | Path | None]:
    try:
        flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    except AttributeError:
        flags = None
    if flags is None or os.open not in os.supports_dir_fd:
        yield _checked_folder(root, create)
        return
    descriptor = os.open(root, flags)
    try:
        for name in (".archkeel", "stories"):
            if create:
                try:
                    os.mkdir(name, dir_fd=descriptor)
                except FileExistsError:
                    pass
            try:
                child = os.open(name, flags, dir_fd=descriptor)
            except FileNotFoundError:
                yield None
                return
            except OSError as error:
                raise ValueError("story directory cannot be a link or non-directory") from error
            os.close(descriptor)
            descriptor = child
        yield descriptor
    finally:
        os.close(descriptor)


def _identity(db: sqlite3.Connection, root: Path) -> tuple[StorySnapshot, dict[str, object]]:
    row = db.execute(
        "SELECT root, artifact_kind, evidence_key, decision_key "
        "FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    if row is None or Path(str(row[0])) != root.resolve():
        raise ValueError("snapshot belongs to another repository")
    if row[1] == "target":
        raise ValueError("stories are not available without collected evidence")
    parts = [
        {"part": p or None, "states": {"source": s, "windows": w, "source_calls": c}}
        for p, s, w, c in db.execute(
            "SELECT part, state_source, state_windows, state_source_calls "
            "FROM coverage_part ORDER BY part"
        )
    ]
    return {"source_digest": str(row[2]), "contract_digest": str(row[3])}, {"parts": parts}


def _location(db: sqlite3.Connection, root: Path, reference: object) -> StoryLocation | None:
    if not isinstance(reference, str):
        return None
    row = db.execute(
        "SELECT sf.path, l.line, sf.digest "
        "FROM location l JOIN source_file sf ON sf.file_id=l.file_id WHERE l.ref_id=?",
        (reference,),
    ).fetchone()
    if row is None or not row[2]:
        return None
    relative = Path(row[0])
    path = root / relative
    if relative.is_absolute() or ".." in relative.parts or path.resolve() != root / relative:
        return None
    try:
        flags = os.O_RDONLY
        if os.name != "nt":
            flags |= os.O_NOFOLLOW | os.O_NONBLOCK
        with os.fdopen(os.open(path, flags), "rb") as stream:
            before = os.fstat(stream.fileno())
            if not stat.S_ISREG(before.st_mode):
                return None
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
            after = os.fstat(stream.fileno())
            if (
                (before.st_mtime_ns, before.st_ctime_ns, before.st_size)
                != (after.st_mtime_ns, after.st_ctime_ns, after.st_size)
                or digest != row[2]
                or path.resolve() != path
            ):
                return None
    except OSError:
        return None
    return {"path": row[0], "line": row[1], "reference": reference}


def _call_evidence(
    db: sqlite3.Connection, root: Path, snapshot: Path, source: str, target: str
) -> tuple[list[StoryLocation], list[dict[str, object]]]:
    evidence: list[StoryLocation] = []
    calls: list[dict[str, object]] = []
    cursor = ""
    while True:
        page = query(
            snapshot,
            root,
            "relations",
            {"element": source, "direction": "out", "kind": "call", "cursor": cursor, "limit": 200},
        )
        items = page["items"]
        if not isinstance(items, list):
            raise ValueError("invalid shared relation page")
        for relation in items:
            if not isinstance(relation, dict):
                raise ValueError("invalid shared call relation")
            data = read_story_relation(json.dumps(relation))
            if data.get("target") != target or data.get("resolution") != "resolved":
                continue
            sites = [
                _location(db, root, site.get("reference"))
                for site in data.get("evidence", [])
                if site.get("role") != "declaration"
            ]
            if sites and all(sites):
                evidence.extend(site for site in sites if site is not None)
                calls.append(relation)
        next_cursor = page["next_cursor"]
        if not isinstance(next_cursor, str):
            break
        cursor = next_cursor
    return evidence, calls


def _step_evidence(
    db: sqlite3.Connection,
    root: Path,
    snapshot: Path,
    step: StoryStep,
    node: str | None,
    location: StoryLocation | None,
    previous: str | None,
    first: bool,
) -> tuple[str, str, list[StoryLocation], list[dict[str, object]]]:
    evidence: list[StoryLocation] = []
    calls: list[dict[str, object]] = []
    transition = step.get("transition", "call")
    status, reason = "unknown", "Definition or call evidence is unavailable."
    if node and location and previous is None and first:
        status, reason = "recorded", "The definition is present in the snapshot."
    elif step.get("claim"):
        status, reason = "claim", "The author claims this step."
    elif transition == "return" and node and location and previous:
        evidence, calls = _call_evidence(db, root, snapshot, node, previous)
        reason = (
            "The caller-to-callee call is recorded; the runtime return is not observed."
            if evidence
            else "The caller-to-callee call and runtime return are not verified."
        )
    elif transition in ("process_request", "process_response") and node and location and previous:
        reason = "The snapshot does not record this subprocess boundary."
    elif step.get("kind") not in (None, "calls"):
        reason = "This relationship kind is not checked by the Explorer."
    elif node and location and previous and step.get("kind") in (None, "calls"):
        evidence, calls = _call_evidence(db, root, snapshot, previous, node)
        if evidence:
            status, reason = "resolved", "The snapshot records a resolved call."
    return status, reason, evidence, calls


def _check(db: sqlite3.Connection, root: Path, snapshot: Path, spec: StorySpec) -> _CheckedStory:
    identity, coverage = _identity(db, root)
    checked: list[_CheckedStep] = []
    previous = None
    for step in spec.get("steps", []):
        cursor = ""
        matches: list[dict[str, object]] = []
        while len(matches) < 2:
            page = query(
                snapshot, root, "search", {"text": step["node"], "cursor": cursor, "limit": 200}
            )
            items = page["items"]
            if not isinstance(items, list):
                raise ValueError("invalid shared search page")
            matches.extend(
                item
                for item in items
                if isinstance(item, dict)
                and item.get("name") == step["node"]
                and item.get("kind") in ("function", "method")
            )
            next_cursor = page["next_cursor"]
            if not isinstance(next_cursor, str):
                break
            cursor = next_cursor
        row = matches[0] if len(matches) == 1 else None
        node = row.get("id") if row else None
        parent = row.get("parent") if row else None
        if node is not None and not isinstance(node, str):
            raise ValueError("invalid story definition in snapshot")
        location = _location(db, root, row.get("source") if row else None)
        module = (
            query(snapshot, root, "containing_module", {"parent": parent})["module"]
            if isinstance(parent, str)
            else None
        )
        if module is not None and not isinstance(module, str):
            raise ValueError("invalid story module in snapshot")
        transition = step.get("transition", "call")
        status, reason, evidence, calls = _step_evidence(
            db, root, snapshot, step, node, location, previous, not checked
        )
        checked.append(
            {
                "node": step["node"],
                "title": step.get("title"),
                "note": step.get("note"),
                "question": step.get("question"),
                "text_status": "claim",
                "transition": transition,
                "chapter": step.get("chapter"),
                "external": external_claim_rows(step.get("external", [])),
                "lane": module,
                "function": step["node"].rsplit(".", 1)[-1],
                "defined_at": location,
                "status": status,
                "reason": reason,
                "evidence": evidence,
                "calls": calls,
            }
        )
        previous = node if location else None
    story = spec["story"]
    return {
        "id": story["id"],
        "title": story["title"],
        "chapters": story.get("chapters", []),
        "snapshot": snapshot.stem,
        "coverage": coverage,
        "rebound": spec["snapshot"] != identity,
        "steps": checked,
    }


def _read_spec(root: Path, story_id: str) -> StorySpec:
    if not isinstance(story_id, str) or not STORY_ID_PATTERN.fullmatch(story_id):
        raise ValueError("invalid story id")
    with _folder(root, create=False) as folder:
        if folder is None:
            raise ValueError("story not found")
        try:
            name = f"{story_id}.story.json"
            if isinstance(folder, Path):
                path = folder / name
                if path.is_symlink() or path.resolve() != path or not path.is_file():
                    raise ValueError("story not found")
                descriptor = os.open(path, os.O_RDONLY)
            else:
                descriptor = os.open(
                    name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=folder
                )
            with os.fdopen(descriptor, "rb") as stream:
                if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
                    raise ValueError("story is not a regular file")
                data = stream.read(_LIMIT + 1)
            if isinstance(folder, Path) and _checked_folder(root, False) != folder:
                raise ValueError("story directory changed")
        except OSError as error:
            raise ValueError("story not found") from error
    if len(data) > _LIMIT:
        raise ValueError("story is too large")
    spec = validate_story_spec(json.loads(data))
    if spec["story"]["id"] != story_id:
        raise ValueError("story id differs from its filename")
    return spec


def read_story(root: Path, snapshot: Path, story_id: str) -> dict[str, object]:
    """Read one stored story and check it again against the pinned snapshot."""
    root = root.resolve(strict=True)
    spec = _read_spec(root, story_id)
    with open_snapshot(snapshot) as db:
        return dict(_check(db, root, snapshot, spec))


def list_stories(root: Path, snapshot: Path) -> list[dict[str, object]]:
    """List bounded story specifications for the selected snapshot."""
    root = root.resolve(strict=True)
    with open_snapshot(snapshot) as db:
        _identity(db, root)
    with _folder(root, create=False) as folder:
        names = [] if folder is None else sorted(os.listdir(folder))
    rows: list[_SavedStory] = []
    for path in names:
        if not path.endswith(".story.json"):
            continue
        name = path.removesuffix(".story.json")
        if STORY_ID_PATTERN.fullmatch(name):
            try:
                item = _read_spec(root, name)
                rows.append(
                    {
                        "id": name,
                        "title": item["story"]["title"],
                        "steps": len(item.get("steps", [])),
                    }
                )
            except (OSError, ValueError):
                rows.append({"id": name, "title": name, "error": "story unavailable"})
    return [dict(row) for row in rows]


def story_template(
    root: Path, snapshot: Path, story_id: str, title: str, functions: list[str]
) -> dict[str, object]:
    """Bind the proposed path to the snapshot without saving it or assigning evidence."""
    with open_snapshot(snapshot) as db:
        identity, _ = _identity(db, root)
    return build_spec(story_id, title, identity, [{"node": name} for name in functions], [])


def save_story(root: Path, snapshot: Path, spec: object) -> dict[str, object]:
    """Create a new story after validating its spec and snapshot identity."""
    spec = validate_story_spec(spec)
    data = (json.dumps(spec, ensure_ascii=False, indent=2) + "\n").encode()
    if len(data) > _LIMIT:
        raise ValueError("story is too large")
    root = root.resolve(strict=True)
    with open_snapshot(snapshot) as db:
        identity, _ = _identity(db, root)
        if spec["snapshot"] != identity:
            raise ValueError("story snapshot does not match")
        checked = dict(_check(db, root, snapshot, spec))
    with _folder(root, create=True) as folder:
        if folder is None:
            raise ValueError("story directory is unavailable")
        name = f"{spec['story']['id']}.story.json"
        if isinstance(folder, Path):
            temporary_path = None
            try:
                with tempfile.NamedTemporaryFile(
                    dir=folder, prefix=".story-", delete=False
                ) as stream:
                    temporary_path = Path(stream.name)
                    stream.write(data)
                    stream.flush()
                    os.fsync(stream.fileno())
                if _checked_folder(root, False) != folder:
                    raise ValueError("story directory changed")
                os.link(temporary_path, folder / name)
            finally:
                if temporary_path is not None:
                    temporary_path.unlink(missing_ok=True)
            return checked
        write_new_at(folder, name, data)
    return checked
