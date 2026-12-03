"""Check the verbatim Explorer assembly and its inline-script safety."""

import json
from pathlib import Path

import pytest

from tools import browser_runtime


def test_flow_runtime_matches_its_ordered_parts() -> None:
    path, source = browser_runtime.source()
    assert path.read_bytes() == source
    manifest = json.loads(browser_runtime.MANIFEST.read_text(encoding="utf-8"))
    offset = len(manifest["prefix"].encode())
    for index, part in enumerate(manifest["parts"]):
        data = (browser_runtime.ROOT / part).read_bytes()
        assert source[offset : offset + len(data)] == data
        offset += len(data)
        if index + 1 < len(manifest["parts"]):
            separator = manifest["separator"].encode()
            assert source[offset : offset + len(separator)] == separator
            offset += len(separator)
    assert source[offset:] == manifest["suffix"].encode()


def test_check_refuses_a_stale_artifact(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    manifest = tmp_path / "manifest.json"
    manifest.write_text(
        json.dumps(
            {
                "artifact": "runtime.js",
                "prefix": "",
                "separator": "",
                "suffix": "",
                "parts": ["part.js"],
            }
        ),
        encoding="utf-8",
    )
    (tmp_path / "part.js").write_text("correct", encoding="utf-8")
    (tmp_path / "runtime.js").write_text("stale", encoding="utf-8")
    monkeypatch.setattr(browser_runtime, "ROOT", tmp_path)
    monkeypatch.setattr(browser_runtime, "MANIFEST", manifest)
    monkeypatch.setattr("sys.argv", ["browser_runtime.py", "--check"])
    with pytest.raises(SystemExit, match="stale"):
        browser_runtime.main()


@pytest.mark.parametrize("unsafe", ["</ScRiPt >", "<!--"])
def test_inline_script_markers_are_refused(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, unsafe: str
) -> None:
    manifest = tmp_path / "manifest.json"
    manifest.write_text(
        json.dumps(
            {
                "artifact": "runtime.js",
                "prefix": "",
                "separator": "\n",
                "suffix": "",
                "parts": ["part.js"],
            }
        ),
        encoding="utf-8",
    )
    (tmp_path / "part.js").write_text(unsafe, encoding="utf-8")
    monkeypatch.setattr(browser_runtime, "ROOT", tmp_path)
    monkeypatch.setattr(browser_runtime, "MANIFEST", manifest)
    with pytest.raises(ValueError, match="not safe"):
        browser_runtime.source()
