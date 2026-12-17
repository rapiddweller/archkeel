# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Prepare the draft release of a verified tag; fetch a published release for PyPI (AD-4401)."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path
from typing import Literal, TypedDict
from urllib.parse import quote

# AD-317, AD-436: the platform wheels, one for each pinned build image of Full. Each carries the
# core. Full builds, installs and runs each one on its platform; the release workflow adds exactly
# these wheels to `dist/` after Full passes (AD-476).
PLATFORM_TAGS = (
    "py3-none-macosx_10_12_x86_64",
    "py3-none-macosx_11_0_arm64",
    "py3-none-manylinux_2_17_x86_64",
    "py3-none-manylinux_2_17_aarch64",
    "py3-none-musllinux_1_2_x86_64",
    "py3-none-win_amd64",
)
SUMS = "SHA256SUMS"
VERSION = re.compile(r"\d+\.\d+\.\d+(?:(?:rc|a|b)\d+)?")
# The draft job creates the release and uploads each asset with the token of the workflow.
WORKFLOW = "github-actions[bot]"


def _run(*args: str) -> bytes:
    return subprocess.run(args, check=True, stdout=subprocess.PIPE).stdout


class ReleaseAsset(TypedDict):
    id: int
    name: str
    uploader: str


class Release(TypedDict):
    id: int
    tag_name: str
    target_commitish: str
    draft: bool
    author: str
    body: str | None
    assets: list[ReleaseAsset]


class GitObject(TypedDict):
    type: Literal["commit", "tag"]
    sha: str


def _api(repository: str, path: str, *args: str) -> object:
    value: object = json.loads(_run("gh", "api", f"repos/{repository}/{path}", *args))
    return value


def _login(value: object) -> str:
    login = value.get("login") if isinstance(value, dict) else None
    if not isinstance(login, str) or not login:
        raise ValueError("release user identity is missing")
    return login


def _release_asset(value: object) -> ReleaseAsset:
    if not isinstance(value, dict):
        raise ValueError("release asset must be an object")
    identity, name = value.get("id"), value.get("name")
    if type(identity) is not int or identity <= 0 or not isinstance(name, str) or not name:
        raise ValueError("invalid release asset identity")
    return {"id": identity, "name": name, "uploader": _login(value.get("uploader"))}


def _release(value: object) -> Release:
    if not isinstance(value, dict):
        raise ValueError("release must be an object")
    identity, tag, commit = value.get("id"), value.get("tag_name"), value.get("target_commitish")
    draft, body, assets = value.get("draft"), value.get("body"), value.get("assets")
    if (
        type(identity) is not int
        or identity <= 0
        or not isinstance(tag, str)
        or not tag
        or not isinstance(commit, str)
        or not commit
        or not isinstance(draft, bool)
        or (body is not None and not isinstance(body, str))
        or not isinstance(assets, list)
    ):
        raise ValueError("invalid release metadata")
    return {
        "id": identity,
        "tag_name": tag,
        "target_commitish": commit,
        "draft": draft,
        "author": _login(value.get("author")),
        "body": body,
        "assets": [_release_asset(asset) for asset in assets],
    }


def _git_object(value: object) -> GitObject:
    if not isinstance(value, dict) or not isinstance(value.get("object"), dict):
        raise ValueError("Git object identity is missing")
    obj = value["object"]
    kind, sha = obj.get("type"), obj.get("sha")
    if not isinstance(sha, str) or re.fullmatch(r"[0-9a-f]{40}", sha) is None:
        raise ValueError("invalid Git object SHA")
    if kind == "commit":
        return {"type": "commit", "sha": sha}
    if kind == "tag":
        return {"type": "tag", "sha": sha}
    raise ValueError("tag must ultimately name a commit")


def _tag_commit(repository: str, tag: str) -> str:
    ref = _api(repository, f"git/ref/tags/{quote(tag, safe='')}")
    if not isinstance(ref, dict) or ref.get("ref") != f"refs/tags/{tag}":
        raise ValueError("GitHub did not return the exact tag ref")
    obj = _git_object(ref)
    seen: set[str] = set()
    while obj["type"] == "tag":
        if obj["sha"] in seen:
            raise ValueError("cyclic annotated tag")
        seen.add(obj["sha"])
        obj = _git_object(_api(repository, f"git/tags/{obj['sha']}"))
    return obj["sha"]


def _version(tag: str) -> str:
    version = tag.removeprefix("v")
    if not VERSION.fullmatch(version):
        raise ValueError("unsupported release tag")
    return version


def _owned(release: Release, commit: str) -> Release:
    """Refuse a release that another commit or another user made."""
    if release["target_commitish"] != commit:
        raise ValueError("release was created for another commit")
    if release["author"] != WORKFLOW or any(a["uploader"] != WORKFLOW for a in release["assets"]):
        raise ValueError("release or one of its assets was not made by the release workflow")
    return release


def _draft(repository: str, tag: str, commit: str) -> Release | None:
    if _tag_commit(repository, tag) != commit:
        raise ValueError("release tag does not name the expected commit")
    pages = _api(repository, "releases?per_page=100", "--paginate", "--slurp")
    if not isinstance(pages, list) or any(not isinstance(page, list) for page in pages):
        raise ValueError("invalid release inventory")
    values = [value for page in pages for value in page]
    if any(not isinstance(value, dict) for value in values):
        raise ValueError("invalid release inventory")
    # Only the release of this tag is checked strictly. Another release cannot block it.
    matches = [_release(value) for value in values if value.get("tag_name") == tag]
    if len(matches) > 1:
        raise ValueError("multiple releases name this tag")
    if not matches:
        return None
    if matches[0]["draft"] is not True:
        raise ValueError("refusing a published release")
    return _owned(matches[0], commit)


def _release_body(notes: Path, repository: str, tag: str, version: str) -> str:
    body = notes.read_text().split("\n# ", 1)[0].strip()
    if not re.match(rf"# ArchKeel {re.escape(version)}(?:\s|$)", body):
        raise ValueError("first release-notes section does not match the tag")
    body = re.sub(r"\n---\s*$", "", body).rstrip()
    return (
        re.sub(
            r"\]\((docs/[^)]+)\)",
            lambda match: (
                f"](https://github.com/{repository}/blob/{quote(tag, safe='')}/{match[1]})"
            ),
            body,
        )
        + "\n"
    )


def _distributions(version: str) -> list[str]:
    # AD-436: only a platform wheel carries the core. A pure wheel refuses each run.
    return [
        *(f"archkeel-{version}-{tag}.whl" for tag in PLATFORM_TAGS),
        f"archkeel-{version}.tar.gz",
    ]


def _sums(files: dict[str, bytes]) -> bytes:
    return "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in sorted(files.items())
    ).encode()


def _local_assets(dist: Path, plugin: Path, version: str) -> dict[str, Path]:
    distributions = {dist / name for name in _distributions(version)}
    found = set(dist.glob("*.whl")) | set(dist.glob("*.tar.gz"))
    if found - distributions - set(dist.glob(f"archkeel-{version}-*.whl")):
        raise ValueError("distribution directory contains another version")
    if found != distributions:
        raise ValueError("expected the sdist and exactly the six platform wheels for this tag")
    archive = plugin / f"archkeel-plugin-{version}.zip"
    if set(plugin.iterdir()) != {archive}:
        raise ValueError("plugin directory must contain only the plugin archive")
    paths = [*sorted(distributions), archive]
    if any(path.is_symlink() or not path.is_file() or path.stat().st_size == 0 for path in paths):
        raise ValueError("release assets must be nonempty regular files")
    return {path.name: path for path in paths}


def _downloads(repository: str, release: Release) -> dict[str, bytes]:
    names = [asset["name"] for asset in release["assets"]]
    if len(set(names)) != len(names):
        raise ValueError("release contains duplicate assets")
    return {
        asset["name"]: _run(
            "gh",
            "api",
            f"repos/{repository}/releases/assets/{asset['id']}",
            "-H",
            "Accept: application/octet-stream",
        )
        for asset in release["assets"]
    }


def _check_draft(repository: str, release: Release, files: dict[str, bytes]) -> set[str]:
    remote = _downloads(repository, release)
    if not remote.keys() <= files.keys():
        raise ValueError("draft contains unexpected assets")
    for name, data in remote.items():
        if data != files[name]:
            raise ValueError(f"downloaded release asset differs: {name}")
    return set(remote)


def draft(repository: str, tag: str, commit: str, dist: Path, plugin: Path, notes: Path) -> None:
    """Create or complete the draft release of the tag. Publication is the owner's decision."""
    version = _version(tag)
    if _run("git", "rev-parse", "HEAD").decode().strip() != commit:
        raise ValueError("checkout does not match the release commit")
    body = _release_body(notes, repository, tag, version)
    local = _local_assets(dist, plugin, version)
    files = {name: path.read_bytes() for name, path in local.items()}
    files[SUMS] = _sums(files)
    release = _draft(repository, tag, commit)
    if release is None:
        with tempfile.TemporaryDirectory() as directory:
            note_file = Path(directory) / "notes.md"
            note_file.write_text(body)
            _run(
                "gh",
                "release",
                "create",
                tag,
                "--repo",
                repository,
                "--draft",
                "--target",
                commit,
                "--verify-tag",
                "--title",
                tag,
                "--notes-file",
                str(note_file),
                *(("--prerelease",) if re.search(r"[a-z]", version) else ()),
            )
        release = _draft(repository, tag, commit)
    if release is None:
        raise ValueError("draft release was not created")
    if release["body"] != body:
        _api(repository, f"releases/{release['id']}", "--method", "PATCH", "-f", f"body={body}")
    existing = _check_draft(repository, release, files)
    with tempfile.TemporaryDirectory() as directory:
        paths = {**local, SUMS: Path(directory) / SUMS}
        paths[SUMS].write_bytes(files[SUMS])
        missing = [str(path) for name, path in sorted(paths.items()) if name not in existing]
        if missing:
            _run("gh", "release", "upload", tag, *missing, "--repo", repository)
    verified = _draft(repository, tag, commit)
    if verified is None or verified["id"] != release["id"] or verified["body"] != body:
        raise ValueError("draft identity changed while its assets were uploaded")
    if _check_draft(repository, verified, files) != files.keys():
        raise ValueError("draft is missing release assets")


def fetch(repository: str, tag: str, commit: str, dist: Path) -> None:
    """Write the distributions of the published release to `dist` after every check passes."""
    version = _version(tag)
    if _tag_commit(repository, tag) != commit:
        raise ValueError("release tag does not name the expected commit")
    release = _release(_api(repository, f"releases/tags/{quote(tag, safe='')}"))
    if release["draft"] or release["tag_name"] != tag:
        raise ValueError("release of the tag is not published")
    _owned(release, commit)
    remote = _downloads(repository, release)
    distributions = _distributions(version)
    expected = {*distributions, f"archkeel-plugin-{version}.zip", SUMS}
    if remote.keys() != expected:
        raise ValueError("release assets differ from the expected set")
    if remote[SUMS] != _sums({n: d for n, d in remote.items() if n != SUMS}):
        raise ValueError("release assets differ from SHA256SUMS")
    dist.mkdir(parents=True)
    for name in distributions:
        (dist / name).write_bytes(remote[name])


def main() -> None:
    repository = os.environ["GITHUB_REPOSITORY"]
    tag, commit = os.environ["GITHUB_REF_NAME"], os.environ["GITHUB_SHA"]
    parser = argparse.ArgumentParser(description=__doc__)
    steps = parser.add_subparsers(required=True)
    prepare = steps.add_parser("draft", help="create or complete the draft release of a tag")
    prepare.add_argument("--dist", type=Path, default=Path("dist"))
    prepare.add_argument("--plugin", type=Path, default=Path("build/plugin-release"))
    prepare.add_argument("--notes", type=Path, default=Path("RELEASE_NOTES.md"))
    prepare.set_defaults(step=lambda a: draft(repository, tag, commit, a.dist, a.plugin, a.notes))
    published = steps.add_parser("fetch", help="fetch and check the published release for PyPI")
    published.add_argument("--dist", type=Path, default=Path("dist"))
    published.set_defaults(step=lambda a: fetch(repository, tag, commit, a.dist))
    args = parser.parse_args()
    args.step(args)


if __name__ == "__main__":
    main()
