# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A tag ends with a checked draft; only a published workflow release reaches PyPI (AD-4401)."""

import hashlib
import json
import re
import subprocess
from pathlib import Path

import pytest

from tools import publish_release

BOT = publish_release.WORKFLOW
PLATFORM_WHEELS = [f"archkeel-5.0.0-{tag}.whl" for tag in publish_release.PLATFORM_TAGS]
DISTRIBUTIONS = {*PLATFORM_WHEELS, "archkeel-5.0.0.tar.gz"}
ASSETS = {*DISTRIBUTIONS, "archkeel-plugin-5.0.0.zip", "SHA256SUMS"}


class Remote:
    """The GitHub API as far as the release tool uses it. It can fail on request."""

    def __init__(self) -> None:
        self.commit = "a" * 40
        self.tag_commit = self.commit
        self.release = None
        self.assets = {}
        self.events = []
        self.fail = None
        self.corrupt = False
        self.move_tag_after_upload = False
        self.tag_ref = None
        self.tag_objects = {}
        self.others = []

    def run(self, args, *, check, stdout=None):
        self.events.append(tuple(args))
        if self.fail == args[0] or self.fail == tuple(args[:3]):
            raise subprocess.CalledProcessError(1, args)
        if args[0] == "git":
            result = self.commit.encode()
        elif args[1:3] == ("release", "create"):
            note_file = Path(args[args.index("--notes-file") + 1])
            self.release = {
                "id": 7,
                "tag_name": "5.0.0",
                "draft": True,
                "target_commitish": args[args.index("--target") + 1],
                "author": {"login": BOT},
                "body": note_file.read_text(),
                "assets": [],
            }
            result = b""
        elif args[1:3] == ("release", "upload"):
            assert "--clobber" not in args
            for value in args[4 : args.index("--repo")]:
                path = Path(value)
                assert path.name not in self.assets
                self.add(path.name, path.read_bytes())
            if self.move_tag_after_upload:
                self.tag_commit = "b" * 40
            result = b""
        elif args[1] == "api":
            result = self.api(args)
            if isinstance(result, subprocess.CompletedProcess):
                return result
            result = json.dumps(result).encode()
        else:
            raise AssertionError(args)
        return subprocess.CompletedProcess(args, 0, result)

    def add(self, name, data, uploader=BOT):
        self.assets[name] = data
        asset_id = max((a["id"] for a in self.release["assets"]), default=0) + 1
        self.release["assets"].append(
            {"id": asset_id, "name": name, "uploader": {"login": uploader}}
        )

    def api(self, args):
        endpoint = args[2]
        if "/git/ref/tags/" in endpoint:
            return {
                "ref": "refs/tags/5.0.0",
                "object": self.tag_ref or {"type": "commit", "sha": self.tag_commit},
            }
        if "/git/tags/" in endpoint:
            return {"object": self.tag_objects[endpoint.rsplit("/", 1)[1]]}
        if endpoint.endswith("releases?per_page=100"):
            return [[*self.others, *([self.release] if self.release else [])]]
        if endpoint.endswith("releases/tags/5.0.0"):
            # GitHub answers 404 for a draft on this endpoint.
            if self.release is None or self.release["draft"]:
                raise subprocess.CalledProcessError(1, args)
            return self.release
        if "/releases/assets/" in endpoint:
            asset = next(
                a for a in self.release["assets"] if str(a["id"]) == endpoint.rsplit("/", 1)[1]
            )
            data = b"corrupt" if self.corrupt else self.assets[asset["name"]]
            return subprocess.CompletedProcess(args, 0, data)
        assert endpoint.endswith("releases/7")
        assert "draft=false" not in args
        self.release["body"] = next(a[5:] for a in args if a.startswith("body="))
        return self.release

    def mutations(self):
        return [
            e
            for e in self.events
            if e[0] == "uv"
            or e[1:3] in (("release", "create"), ("release", "upload"))
            or "PATCH" in e
        ]


@pytest.fixture
def release(tmp_path, monkeypatch):
    dist = tmp_path / "dist"
    plugin = tmp_path / "plugin"
    dist.mkdir()
    plugin.mkdir()
    for name in PLATFORM_WHEELS:
        (dist / name).write_bytes(name.encode())
    (dist / "archkeel-5.0.0.tar.gz").write_bytes(b"sdist")
    (plugin / "archkeel-plugin-5.0.0.zip").write_bytes(b"plugin")
    notes = tmp_path / "notes.md"
    notes.write_text(
        "# ArchKeel 5.0.0 — Release\n\n## Highlights\n\nNew.\n\n# ArchKeel 4.0.1\nOld.\n"
    )
    remote = Remote()
    monkeypatch.setattr(publish_release.subprocess, "run", remote.run)
    return remote, dist, plugin, notes


def draft(release, tag="5.0.0"):
    remote, dist, plugin, notes = release
    publish_release.draft("owner/repo", tag, remote.commit, dist, plugin, notes)


def publish(remote):
    """The owner clicks "Publish release" in the GitHub page."""
    remote.release["draft"] = False


def fetch(release, out, tag="5.0.0"):
    publish_release.fetch("owner/repo", tag, release[0].commit, out)


def test_a_tag_creates_one_complete_draft_and_stops(release):
    draft(release)
    remote = release[0]
    assert remote.release["draft"] and remote.release["id"] == 7
    assert set(remote.assets) == ASSETS
    assert "4.0.1" not in remote.release["body"] and "## Highlights" in remote.release["body"]
    assert len([e for e in remote.events if e[1:3] == ("release", "create")]) == 1
    # Nothing goes to PyPI and nothing publishes the draft.
    assert not any(e[0] == "uv" or "draft=false" in e for e in remote.events)
    sums = dict(
        line.split("  ")[::-1] for line in remote.assets["SHA256SUMS"].decode().splitlines()
    )
    assert sums.keys() == ASSETS - {"SHA256SUMS"}
    assert all(hashlib.sha256(remote.assets[n]).hexdigest() == d for n, d in sums.items())
    # Each existing asset is read before the upload, and each asset again after it.
    assert len([e for e in remote.events if "Accept: application/octet-stream" in e]) == 8


@pytest.mark.parametrize(
    "failed", [("gh", "release", "upload"), ("gh", "api", "repos/owner/repo/releases/assets/1")]
)
def test_a_failed_draft_stays_a_draft_and_a_rerun_completes_it(release, failed):
    remote = release[0]
    if failed[1] == "api":
        draft(release)
        remote.events.clear()
    remote.fail = failed
    with pytest.raises(subprocess.CalledProcessError):
        draft(release)
    remote.fail = None
    draft(release)
    assert remote.release["draft"] and set(remote.assets) == ASSETS
    assert len([e for e in remote.events if e[1:3] == ("release", "create")]) <= 1


def test_corrupt_download_fails_the_draft(release):
    draft(release)
    remote = release[0]
    remote.corrupt = True
    with pytest.raises(ValueError, match="downloaded release asset differs"):
        draft(release)


def test_a_rerun_reuses_the_draft_without_overwriting_assets(release):
    draft(release)
    remote = release[0]
    remote.events.clear()
    draft(release)
    assert remote.mutations() == []


@pytest.mark.parametrize(
    "change", ["published", "commit", "unexpected", "bytes", "author", "uploader"]
)
def test_a_conflicting_existing_release_is_never_changed(release, change):
    draft(release)
    remote = release[0]
    if change == "published":
        publish(remote)
    elif change == "commit":
        remote.release["target_commitish"] = "b" * 40
    elif change == "unexpected":
        remote.add("foreign.zip", b"foreign")
    elif change == "bytes":
        remote.assets[next(iter(remote.assets))] = b"different"
    elif change == "author":
        remote.release["author"] = {"login": "someone"}
    else:
        remote.release["assets"][0]["uploader"] = {"login": "someone"}
    remote.events.clear()
    with pytest.raises(ValueError):
        draft(release)
    assert remote.mutations() == []


@pytest.mark.parametrize("change", ["tag", "notes", "missing", "plugin", "version"])
def test_invalid_inputs_fail_before_any_release_mutation(release, change):
    remote, dist, plugin, notes = release
    tag = "5.0.0"
    if change == "tag":
        remote.tag_commit = "b" * 40
    elif change == "notes":
        notes.write_text("# ArchKeel 4.0.1\n")
    elif change == "missing":
        next(dist.glob("*.whl")).unlink()
    elif change == "plugin":
        (plugin / "archkeel-plugin-5.0.0.zip.sha256").write_text("x\n")
    else:
        tag = "5.0.0.dev0"
    with pytest.raises(ValueError):
        draft(release, tag)
    assert remote.release is None


def test_a_partially_uploaded_draft_resumes_without_replacing_existing_bytes(release):
    remote = release[0]
    draft(release)
    kept = remote.release["assets"][:1]
    remote.release["assets"] = kept
    remote.assets = {kept[0]["name"]: remote.assets[kept[0]["name"]]}
    remote.events.clear()
    draft(release)
    upload = next(e for e in remote.events if e[1:3] == ("release", "upload"))
    assert len(upload[4 : upload.index("--repo")]) == 7
    assert remote.release["draft"] and set(remote.assets) == ASSETS


def test_a_moved_tag_fails_the_draft(release):
    remote = release[0]
    remote.move_tag_after_upload = True
    with pytest.raises(ValueError, match="tag does not name"):
        draft(release)


def test_release_inventory_failure_is_not_mistaken_for_missing_release(release):
    remote = release[0]
    remote.fail = ("gh", "api", "repos/owner/repo/releases?per_page=100")
    with pytest.raises(subprocess.CalledProcessError):
        draft(release)
    assert remote.release is None


@pytest.mark.parametrize(
    "directory,name", [("dist", "archkeel-4.0.1.tar.gz"), ("plugin", "foreign.zip")]
)
def test_unexpected_local_assets_stop_before_creating_a_draft(release, directory, name):
    remote, dist, plugin, _ = release
    ((dist if directory == "dist" else plugin) / name).write_bytes(b"foreign")
    with pytest.raises(ValueError):
        draft(release)
    assert remote.release is None


@pytest.mark.parametrize(
    "field,value",
    [
        ("id", True),
        ("id", "7"),
        ("draft", "false"),
        ("target_commitish", []),
        ("author", None),
        ("body", []),
        ("assets", {}),
        ("assets", [{"id": 1, "name": None, "uploader": {"login": BOT}}]),
        ("assets", [{"id": False, "name": "x", "uploader": {"login": BOT}}]),
        ("assets", [{"id": 1, "name": "x", "uploader": None}]),
    ],
)
def test_malformed_release_metadata_blocks_the_draft(release, field, value):
    remote = release[0]
    remote.release = {
        "id": 7,
        "tag_name": "5.0.0",
        "target_commitish": remote.commit,
        "draft": True,
        "author": {"login": BOT},
        "body": None,
        "assets": [],
    }
    remote.release[field] = value
    with pytest.raises(ValueError):
        draft(release)
    assert remote.mutations() == []


def test_an_unrelated_release_with_a_null_uploader_does_not_block_the_draft(release):
    remote = release[0]
    # The live asset shape (GET 2026-12-17) of another tag, with the uploader of a deleted account.
    asset = {"id": 800166282, "name": "archkeel-4.0.1-py3-none-any.whl", "uploader": None}
    remote.others = [{"id": 5, "tag_name": "4.0.1", "author": None, "assets": [asset]}]
    draft(release)
    assert remote.release["draft"] and set(remote.assets) == ASSETS


def test_nested_annotated_tag_is_resolved_through_exact_git_objects(release):
    remote = release[0]
    remote.tag_ref = {"type": "tag", "sha": "c" * 40}
    remote.tag_objects = {
        "c" * 40: {"type": "tag", "sha": "d" * 40},
        "d" * 40: {"type": "commit", "sha": remote.commit},
    }
    draft(release)
    assert remote.release["draft"]
    assert not any("/commits/" in e[2] for e in remote.events if e[:2] == ("gh", "api"))


@pytest.mark.parametrize(
    "kind,sha", [("tree", "a" * 40), ("commit", "not-a-sha"), ("tag", "c" * 40)]
)
def test_invalid_or_cyclic_tag_cannot_create_release(release, kind, sha):
    remote = release[0]
    remote.tag_ref = {"type": kind, "sha": sha}
    remote.tag_objects = {"c" * 40: {"type": "tag", "sha": "c" * 40}}
    with pytest.raises(ValueError):
        draft(release)
    assert remote.release is None


def test_release_body_uses_public_tag_links_and_omits_historical_separator(release):
    remote, _, _, notes = release
    notes.write_text(
        "# ArchKeel 5.0.0 — Release\n\n"
        "[guide](docs/reference.md#compatibility) and [web](https://example.org).\n"
        "\n---\n\n# ArchKeel 4.0.1\nHistorical.\n"
    )
    draft(release)
    assert remote.release["body"] == (
        "# ArchKeel 5.0.0 — Release\n\n"
        "[guide](https://github.com/owner/repo/blob/5.0.0/docs/reference.md#compatibility) "
        "and [web](https://example.org).\n"
    )


@pytest.mark.parametrize(
    "missing,added",
    [
        (PLATFORM_WHEELS[4:], []),
        (PLATFORM_WHEELS, []),
        ([], ["archkeel-5.0.0-py3-none-manylinux_2_28_x86_64.whl"]),
        ([], ["archkeel-5.0.0-cp311-cp311-win_amd64.whl"]),
        # AD-436: a pure wheel carries no core, so its package refuses each run.
        ([], ["archkeel-5.0.0-py3-none-any.whl"]),
        (PLATFORM_WHEELS, ["archkeel-5.0.0-py3-none-any.whl"]),
    ],
    ids=["one-missing", "no-wheel", "unknown-tag", "abi-tag", "pure-wheel", "only-pure-wheel"],
)
def test_a_release_has_exactly_the_five_platform_wheels(release, missing, added):
    remote, dist, _, _ = release
    for name in missing:
        (dist / name).unlink()
    for name in added:
        (dist / name).write_bytes(name.encode())
    with pytest.raises(ValueError, match="exactly the five platform wheels"):
        draft(release)
    assert remote.release is None


def test_a_published_release_gives_exactly_its_distributions_and_changes_nothing(release, tmp_path):
    draft(release)
    remote = release[0]
    publish(remote)
    remote.events.clear()
    out = tmp_path / "pypi"
    fetch(release, out)
    assert {path.name for path in out.iterdir()} == DISTRIBUTIONS
    assert all((out / name).read_bytes() == remote.assets[name] for name in DISTRIBUTIONS)
    assert remote.mutations() == []
    assert not any(e[0] == "git" for e in remote.events)


@pytest.mark.parametrize(
    "change",
    [
        "draft",
        "tag",
        "moved",
        "commit",
        "author",
        "extra",
        "missing",
        "bytes",
        "foreign-sums",
        "corrupt",
    ],
)
def test_a_published_release_that_differs_is_refused(release, tmp_path, change):
    draft(release)
    remote = release[0]
    publish(remote)
    tag = "5.0.0"
    first = remote.release["assets"][0]["name"]
    if change == "draft":
        remote.release["draft"] = True
    elif change == "tag":
        tag = "main-build"
    elif change == "moved":
        remote.tag_commit = "b" * 40
    elif change == "commit":
        remote.release["target_commitish"] = "b" * 40
    elif change == "author":
        remote.release["author"] = {"login": "someone"}
    elif change == "extra":
        remote.add("archkeel-5.0.0-py3-none-any.whl", b"pure")
    elif change == "missing":
        remote.release["assets"] = remote.release["assets"][1:]
    elif change == "bytes":
        remote.assets[first] = b"other bytes"
    elif change == "foreign-sums":
        # A person replaces a wheel and SHA256SUMS so that both agree.
        remote.assets[first] = b"other bytes"
        files = {n: d for n, d in remote.assets.items() if n != "SHA256SUMS"}
        sums = publish_release._sums(files)
        remote.release["assets"] = [
            a for a in remote.release["assets"] if a["name"] not in {first, "SHA256SUMS"}
        ]
        remote.add(first, b"other bytes", uploader="someone")
        remote.add("SHA256SUMS", sums, uploader="someone")
    else:
        remote.corrupt = True
    out = tmp_path / "pypi"
    with pytest.raises((ValueError, subprocess.CalledProcessError)):
        fetch(release, out, tag)
    assert not out.exists()


def _jobs(workflow: str) -> dict[str, str]:
    text = (Path(__file__).parents[1] / ".github/workflows" / workflow).read_text()
    parts = re.split(r"^  ([\w-]+):\n", text.split("\njobs:\n", 1)[1], flags=re.MULTILINE)
    return dict(zip(parts[1::2], parts[2::2], strict=True))


def test_a_tag_push_drafts_and_only_a_published_release_uploads_to_pypi():
    jobs = _jobs("release.yml")
    assert "if: github.event_name != 'release'" in jobs["verify"]
    assert "if: github.event_name != 'release'" in jobs["wheels"]
    assert "github.event_name == 'push'" in jobs["build"]
    assert "needs: [verify, wheels, verified]" in jobs["build"] and "needs: build" in jobs["draft"]
    assert "publish_release draft" in jobs["draft"]
    assert "environment" not in jobs["draft"] and "id-token" not in jobs["draft"]
    assert "uv publish" not in jobs["draft"]
    publish_job = jobs["publish"]
    assert "if: github.event_name == 'release'" in publish_job and "needs:" not in publish_job
    assert "name: pypi" in publish_job and "id-token: write" in publish_job
    assert "contents: read" in publish_job and "contents: write" not in publish_job
    # It builds nothing: it fetches the release files, attests them and uploads them.
    assert "make " not in publish_job and "artifact" not in publish_job
    assert "publish_release fetch" in publish_job and "dist/*.whl dist/*.tar.gz" in publish_job
    # The registry reads the package from PyPI, so its entry comes last and cannot stop the upload.
    registry = jobs["registry"]
    assert "needs: publish" in registry and "!github.event.release.prerelease" in registry
    assert "mcp-publisher\" publish" in registry and "mcp-publisher" not in publish_job


def test_plugin_upload_selects_only_the_archive_from_the_exporter_directory(tmp_path):
    step = _jobs("release.yml")["build"].split("      - name: Upload plugin archive\n", 1)[1]
    pattern = re.search(r"          path: (\S+)\n", step)[1]
    output = tmp_path / "build/plugin-release"
    unpacked = output / "archkeel-plugin-5.0.0"
    unpacked.mkdir(parents=True)
    (unpacked / "manifest.json").write_text("{}")
    archive = output / "archkeel-plugin-5.0.0.zip"
    archive.write_bytes(b"plugin")
    archive.with_suffix(".zip.sha256").write_text("x  archkeel-plugin-5.0.0.zip\n")
    # Execute the workflow's actual upload pattern against the exporter's layout.
    assert set(tmp_path.glob(pattern)) == {archive}
