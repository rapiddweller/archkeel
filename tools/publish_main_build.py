# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the tested wheels of a main push; keep the newest 30 builds (AD-863, AD-4401)."""

import hashlib
import json
import os
import re
import shutil
import subprocess
import zipfile
from pathlib import Path

TAGS = {
    "py3-none-manylinux_2_17_x86_64",
    "py3-none-manylinux_2_17_aarch64",
    "py3-none-musllinux_1_2_x86_64",
    "py3-none-macosx_10_12_x86_64",
    "py3-none-macosx_11_0_arm64",
}
LINKS = "https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build"
RELEASE = "main-build"
SUMS = "SHA256SUMS"
STAGING = ".staging"
PREVIOUS = ".old"
TITLE = "Latest main build (not a release)"
# These builds stay public: a consumer can pin an exact version until 5.0.0 is on PyPI (#2183).
KEEP = 30
WHEEL = re.compile(rf"archkeel-([^-]+)-({'|'.join(map(re.escape, TAGS))})\.whl")
# Only these names are ours. Any other asset of the release stays.
OWN = re.compile(
    rf"archkeel-[^-]+-({'|'.join(map(re.escape, TAGS))})\.whl(\.staging)?"
    rf"|{SUMS}(\.staging|\.old)?"
)


def command(*args: str) -> str:
    done = subprocess.run(args, text=True, capture_output=True)
    if done.returncode:
        raise RuntimeError(f"{' '.join(args[:4])} failed: {done.stderr.strip()}")
    return done.stdout


def is_ancestor(old: str, new: str) -> bool:
    code = subprocess.run(["git", "merge-base", "--is-ancestor", old, new]).returncode
    if code > 1:
        raise RuntimeError(f"Cannot compare {old} with {new}")
    return code == 0


def commit_of(version: str) -> str:
    abbreviated = version.partition("+g")[2]
    done = subprocess.run(
        ["git", "rev-parse", "--verify", "--quiet", f"{abbreviated}^{{commit}}"],
        text=True,
        capture_output=True,
    )
    if not abbreviated or done.returncode:
        raise ValueError(f"The commit of version {version} is unknown here")
    return done.stdout.strip()


def depth(version: str) -> int:
    """The age of a build: the number of commits that lead to it. Main history is linear."""
    done = subprocess.run(
        ["git", "rev-list", "--count", commit_of(version)], text=True, capture_output=True
    )
    if done.returncode:
        raise RuntimeError(f"Cannot count the commits of version {version}")
    return int(done.stdout)


def retained(assets: dict[str, dict], current: str) -> list[str]:
    """The public wheels of the newest older builds. The build `current` is always kept."""
    older: dict[str, list[str]] = {}
    for name in assets:
        found = WHEEL.fullmatch(name)
        if found and found[1] != current:
            older.setdefault(found[1], []).append(name)
    newest = sorted(older, key=depth, reverse=True)[: KEEP - 1]
    return sorted(name for version in newest for name in older[version])


def digest(data: bytes) -> str:
    return "sha256:" + hashlib.sha256(data).hexdigest()


def candidate(sha: str) -> list[Path]:
    wheels = sorted(Path("dist").glob("*.whl"))
    matches = [WHEEL.fullmatch(wheel.name) for wheel in wheels]
    if not wheels or any(match is None for match in matches):
        raise ValueError(f"Expected wheels with known platform tags: {wheels}")
    # B3: main merges build a subset of TAGS; accept any non-empty unique subset of one version.
    versions = {match[1] for match in matches if match is not None}
    tags = {match[2] for match in matches if match is not None}
    if len(versions) != 1 or len(tags) != len(wheels):
        raise ValueError(f"Expected unique platform wheels of one version: {wheels}")
    (version,) = versions
    # hatch-vcs puts the abbreviated commit after "+g". A wheel of another commit must not pass.
    _, marker, abbreviated = version.partition("+g")
    if not marker or not abbreviated or not sha.startswith(abbreviated):
        raise ValueError(f"The wheels of {version} were not built from {sha}")
    for wheel in wheels:
        try:
            with zipfile.ZipFile(wheel) as archive:
                metadata = [n for n in archive.namelist() if n.endswith(".dist-info/METADATA")]
                lines = archive.read(metadata[0]).decode().splitlines() if metadata else []
                if archive.testzip() is not None or f"Version: {version}" not in lines:
                    raise ValueError(f"{wheel.name} is damaged or carries another version")
        except zipfile.BadZipFile as exc:
            raise ValueError(f"{wheel.name} is damaged or carries another version") from exc
    return wheels


def assets_of(repo: str, release: dict) -> dict[str, dict]:
    # Up to KEEP builds of platform wheels are public: one page of 100 is not enough (#2183).
    path = f"repos/{repo}/releases/{release['id']}/assets?per_page=100"
    pages = json.loads(command("gh", "api", "--paginate", "--slurp", path))
    if not isinstance(pages, list) or any(not isinstance(page, list) for page in pages):
        raise ValueError("The asset inventory of the release is not a list of pages")
    return {item["name"]: item for page in pages for item in page}


def rename(repo: str, asset: dict, name: str) -> None:
    command(
        "gh",
        "api",
        "-X",
        "PATCH",
        f"repos/{repo}/releases/assets/{asset['id']}",
        "-f",
        f"name={name}",
    )


def remove(repo: str, asset: dict) -> None:
    command("gh", "api", "-X", "DELETE", f"repos/{repo}/releases/assets/{asset['id']}")


def notes_of(sha: str, date: str, version: str, wheels: list[str], run: str) -> str:
    # hatch-vcs makes `<next>.devN+g<sha>`. Its `.dev0` is the lowest version of the line.
    floor = version.partition(".dev")[0] + ".dev0"
    exact = f"'archkeel[mcp]=={version}'"
    newest = f"'archkeel[mcp]>={floor}'"
    uv = f"uv tool install --no-build-package archkeel --find-links {LINKS}"
    pip = f"pip install --only-binary=archkeel --find-links {LINKS}"
    return (
        "Latest main build, not a release. Each wheel was built, installed and run on its target.\n"
        "Full verification and release acceptance are separate and do not gate this build.\n\n"
        f"Commit: {sha}\nDate: {date}\nVersion: {version}\nRun: {run}\n\n"
        + "".join(f"- {name}\n" for name in wheels)
        + f"\n{SUMS} lists the digest of each wheel of the newest {KEEP} builds."
        + " The older builds stay under their own names.\n\n"
        + f"Install exactly this build:\n\n```sh\n{uv} {exact}\n{pip} {exact}\n```\n\n"
        + f"Install the newest main build:\n\n```sh\n{uv} {newest}\n{pip} {newest}\n```\n\n"
        + "These commands never build archkeel from source.\n"
    )


def main() -> None:
    # AD-4440: the commit and the run that built the wheels, not the run of this publication.
    sha = os.environ["BUILD_SHA"]
    repo = os.environ["GITHUB_REPOSITORY"]
    wheels = candidate(sha)
    current = wheels[0].name.split("-")[1]

    release = json.loads(command("gh", "api", f"repos/{repo}/releases/tags/{RELEASE}"))
    if release["draft"] or not release["prerelease"]:
        raise ValueError(f"{RELEASE} must stay a published pre-release")
    published = re.search(r"^Commit: ([0-9a-f]{40})\s*$", release["body"] or "", re.MULTILINE)
    if published is None:
        raise ValueError(f"The notes of {RELEASE} name no commit")
    # A stopped promotion can show wheels of a newer commit while the notes name an older one.
    # A build replaces only a set that it descends from, whatever the notes say.
    assets = assets_of(repo, release)
    versions = {
        name.split("-")[1]
        for name in assets
        if OWN.fullmatch(name) and name.endswith((".whl", ".whl" + STAGING))
    }
    seen = {published[1], *map(commit_of, versions)}
    newer = sorted(commit for commit in seen if not is_ancestor(commit, sha))
    if newer:
        print(f"Skipped: {sha} does not descend from {newer[0]}, which is public or staged")
        return

    # A name that is already public keeps its published bytes. A rerun may build other bytes.
    final = {}
    for wheel in wheels:
        public = assets.get(wheel.name)
        if public is not None and not public.get("digest"):
            raise ValueError(f"The published {wheel.name} has no digest")
        final[wheel.name] = public["digest"] if public else digest(wheel.read_bytes())
    # The sums list each public wheel that stays, also the older builds (#2183).
    listed = {n: assets[n]["digest"] for n in retained(assets, current) if assets[n].get("digest")}
    listed.update(final)
    sums = "".join(
        f"{value.removeprefix('sha256:')}  {name}\n" for name, value in sorted(listed.items())
    )
    sums_digest = digest(sums.encode())

    stage = Path("dist/staging")
    shutil.rmtree(stage, ignore_errors=True)
    stage.mkdir(parents=True)
    wanted = {
        wheel.name + STAGING: (wheel, final[wheel.name])
        for wheel in wheels
        if wheel.name not in assets
    }
    if assets.get(SUMS, {}).get("digest") != sums_digest:
        (stage / (SUMS + STAGING)).write_text(sums, encoding="utf-8")
        wanted[SUMS + STAGING] = (stage / (SUMS + STAGING), sums_digest)
    for name, (source, expected) in wanted.items():
        have = assets.get(name)
        if have is not None and have.get("digest") == expected:
            continue
        if have is not None:
            remove(repo, have)
        upload = stage / name
        if not upload.exists():
            shutil.copyfile(source, upload)
        command("gh", "release", "upload", RELEASE, str(upload))

    # Every check passes before the first public name changes.
    assets = assets_of(repo, release)
    for name, value in final.items():
        if (assets.get(name) or assets.get(name + STAGING) or {}).get("digest") != value:
            raise ValueError(f"{name} is not complete or does not match; nothing was promoted")
    if sums_digest not in {assets.get(n, {}).get("digest") for n in (SUMS, SUMS + STAGING)}:
        raise ValueError("SHA256SUMS does not match; nothing was promoted")

    for name in final:
        if name not in assets:
            rename(repo, assets[name + STAGING], name)
    if assets.get(SUMS, {}).get("digest") != sums_digest:
        if SUMS in assets:
            if SUMS + PREVIOUS in assets:
                remove(repo, assets[SUMS + PREVIOUS])
            rename(repo, assets[SUMS], SUMS + PREVIOUS)
        rename(repo, assets[SUMS + STAGING], SUMS)

    date = command("git", "show", "-s", "--format=%cI", sha).strip()
    notes = Path("dist/notes.txt")
    run = f"{os.environ['GITHUB_SERVER_URL']}/{repo}/actions/runs/{os.environ['BUILD_RUN_ID']}"
    notes.write_text(notes_of(sha, date, current, sorted(final), run), encoding="utf-8")
    command(
        "gh",
        "release",
        "edit",
        RELEASE,
        "--prerelease",
        "--latest=false",
        "--title",
        TITLE,
        "--notes-file",
        str(notes),
    )

    assets = assets_of(repo, release)
    if any(assets.get(name, {}).get("digest") != value for name, value in final.items()) or (
        assets.get(SUMS, {}).get("digest") != sums_digest
    ):
        raise ValueError("The promoted set does not match; old files stay")
    command(
        "gh",
        "api",
        "-X",
        "PATCH",
        f"repos/{repo}/git/refs/tags/{RELEASE}",
        "-f",
        f"sha={sha}",
        "-F",
        "force=true",
    )
    # Only now is a build past the newest KEEP obsolete. Names that are not ours stay.
    keep = {*final, SUMS, *retained(assets, current)}
    for name, asset in assets.items():
        if name not in keep and OWN.fullmatch(name):
            remove(repo, asset)


if __name__ == "__main__":
    main()
