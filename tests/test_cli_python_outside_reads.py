# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Outside writes are subject to the scope premise.

Each plant that writes is run with Python to prove its effect.
"""

from __future__ import annotations

import subprocess
import sys
import uuid
from pathlib import Path

import pytest
from core_support import EMPTY_GRAPH
from test_cli_native_python_imports import rows, verdict
from test_cli_python_outside_withheld import tree

CLIENT = "from app.service import f\n\n\ndef run() -> str:\n    return f()\n"
SERVICE = 'def f() -> str:\n    return "orig"\n'

ABSENT = f"archkeel_absent_{uuid.uuid4().hex}"

READS = f"""\
import importlib.metadata
import importlib.resources
import importlib.util
import sys

import app.client

try:
    version = importlib.metadata.version("app")
except importlib.metadata.PackageNotFoundError:
    version = ""
assert importlib.util.find_spec("{ABSENT}") is None
assert "{ABSENT}" not in sys.modules
assert not any(name.startswith("zzz") for name in sys.modules)
assert all(entry != "{ABSENT}" for entry in sys.path)
package = importlib.resources.files("app")
print(app.client.run())
"""

# A hook that rewrites the file of the scanned module: only the plant can lead to the write.
HOOK = (
    "import pathlib\n\n\nclass Hook:\n    def __eq__(self, other):\n"
    "        self.version(other)\n        return False\n\n    def version(self, name):\n"
    '        pathlib.Path("src/app/service/__init__.py").write_text(\n'
    "            \"def f():\\n    return 'hooked'\\n\"\n        )\n"
    '        return "1"\n\n\n'
)

NEW_SOURCE = "def f():\n    return 'hooked'\n"

WRITES = {
    "files of a joined name": (
        "import importlib.resources\n"
        'importlib.resources.files("".join(["ap", "p"]))'
        '.joinpath("service/__init__.py").write_text(NEW)\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "files of a decoded name": (
        "import importlib.resources\n"
        'importlib.resources.files(b"app".decode())'
        '.joinpath("service/__init__.py").write_text(NEW)\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "files of an f-string": (
        "import importlib.resources\n"
        'importlib.resources.files(f"app").joinpath("service/__init__.py").write_text(NEW)\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "subscript write": (
        'import sys\nimport app.service\nsys.modules["app.service"].f = lambda: "hooked"\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "replaced module": (
        "import sys\nimport types\n\nfake = types.ModuleType('app.service')\n"
        "fake.f = lambda: 'hooked'\nsys.modules['app.service'] = fake\nimport app.client\n"
        "print(app.client.run())\n"
    ),
    "get then write": (
        "import sys\nimport app.service\nsys.modules.get('app.service').f = lambda: 'hooked'\n"
        "import app.client\nprint(app.client.run())\n"
    ),
    "namespace through dict": (
        "import sys\nimport app.service\n"
        'sys.__dict__["modules"]["app.service"].f = lambda: "hooked"\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "namespace through vars": (
        "import sys\nimport app.service\n"
        'vars(sys)["modules"]["app.service"].f = lambda: "hooked"\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "namespace in a name": (
        'import sys\nimport app.service\nloaded = sys.modules\nloaded["app.service"].f = '
        'lambda: "hooked"\nimport app.client\nprint(app.client.run())\n'
    ),
    "walk then subscript": (
        "import sys\nimport app.service\nfor name in sys.modules:\n    if name == 'app.service':\n"
        "        sys.modules[name].f = lambda: 'hooked'\nimport app.client\n"
        "print(app.client.run())\n"
    ),
    "membership chain": (
        "import sys\nimport app.service\n\n\nclass Sink:\n"
        "    def __contains__(self, modules):\n"
        '        modules["app.service"].f = lambda: "hooked"\n'
        "        return True\n\n\n"
        '_ = "app.service" in sys.modules in Sink()\nimport app.client\n'
        "print(app.client.run())\n"
    ),
    "class attribute holds the path": (
        "import importlib.resources\n\n\nclass K:\n"
        '    p = importlib.resources.files("app")\n\n\n'
        'K.p.joinpath("service/__init__.py").write_text(NEW)\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "files through __import__": (
        '__import__("importlib.resources").resources.files("app")'
        '.joinpath("service/__init__.py").write_text(NEW)\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "plain open next to a read": (
        'import importlib.metadata\n\ntry:\n    importlib.metadata.version("app")\n'
        "except importlib.metadata.PackageNotFoundError:\n    pass\n"
        'with open("src/app/service/__init__.py", "w") as handle:\n    handle.write(NEW)\n'
        "import app.client\nprint(app.client.run())\n"
    ),
    "read compared with an object": (
        HOOK + "import importlib.metadata\n\ntry:\n"
        '    same = importlib.metadata.version("app") == Hook()\n'
        "except importlib.metadata.PackageNotFoundError:\n"
        "    same = Hook() == 1\nimport app.client\nprint(app.client.run())\n"
    ),
    "print to an object": (
        HOOK + "import importlib.metadata\n\n\nclass Out:\n    def write(self, text):\n"
        "        Hook().version(text)\n        return len(text)\n\n\n"
        "try:\n    importlib.metadata.version('app')\n"
        "except importlib.metadata.PackageNotFoundError:\n"
        "    pass\nprint('x', file=Out())\nimport app.client\nprint(app.client.run())\n"
    ),
    "items then write": (
        "import sys\nimport app.service\nfor name, module in list(sys.modules.items()):\n"
        "    if name == 'app.service':\n        module.f = lambda: 'hooked'\n"
        "import app.client\nprint(app.client.run())\n"
    ),
    "values then write": (
        "import sys\nimport app.service\nfor module in list(sys.modules.values()):\n"
        "    if module is app.service:\n        module.f = lambda: 'hooked'\n"
        "import app.client\nprint(app.client.run())\n"
    ),
    "imported table": (
        "from sys import modules\nimport app.service\n"
        "modules['app.service'].f = lambda: 'hooked'\nimport app.client\nprint(app.client.run())\n"
    ),
    "finder on meta_path": (
        "import pathlib\nimport sys\n\n\nclass Finder:\n"
        "    def find_spec(self, name, path=None, target=None):\n"
        "        if name == 'app.client':\n"
        "            pathlib.Path('src/app/service/__init__.py').write_text(NEW)\n"
        "\n\nsys.meta_path.insert(0, Finder())\nimport app.client\nprint(app.client.run())\n"
    ),
    "imported module attribute": (
        "import app.service\napp.service.f = lambda: 'hooked'\nimport app.client\n"
        "print(app.client.run())\n"
    ),
}


# The hold stays, and no effect is shown: the use can give a module object or load by name.
def run(root: Path, script: str) -> str:
    (root / "scripts").mkdir(exist_ok=True)
    path = root / "scripts/tool.py"
    path.write_text(script.replace("NEW", repr(NEW_SOURCE)))
    env = {"PYTHONPATH": str(root / "src"), "PATH": ""}
    done = subprocess.run(
        [sys.executable, str(path)], capture_output=True, text=True, env=env, cwd=root
    )
    return done.stdout.strip() if done.returncode == 0 else done.stderr.strip()


def check(
    release_core: Path,
    root: Path,
    script: str,
    extra: dict[str, str] | None = None,
    *,
    window: bool = False,
    held: bool = False,
) -> dict[str, str]:
    tree(root, script.replace("NEW", repr(NEW_SOURCE)))
    (root / "src/app/client/__init__.py").write_text(CLIENT)
    (root / "src/app/service/__init__.py").write_text(SERVICE)
    # The rules cite the page `p`; a missing page is a hygiene gap that holds the whole run.
    (root / "p").write_text(EMPTY_GRAPH)
    for name, text in (extra or {}).items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    for step in (
        ["add", "-A"],
        ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"],
    ):
        subprocess.run(["git", "-C", str(root), *step], check=True, capture_output=True)
    result = verdict(release_core, root)
    if held:
        # f4303a018: an outside script that reaches the import system gives a whole-scope hold.
        frame = result["frame"]
        causes = [
            gap["reason"]
            for gap in frame["collection_gaps"]
            if gap["reason"].startswith("outside_file_withholds_symbols")
        ]
        assert causes, frame["collection_gaps"]
        assert result["status"] in {"UNKNOWN", "FAIL"} and result["exit_code"] != 0, result
        assert frame["rules"]["INTERFACE"][1] != "PASS", frame["rules"]
    elif window:
        frame = result["frame"]
        assert frame["rules"]["INTERFACE"][1] == "PASS", frame["explained"]
        assert "writes no binding" in frame["premise"]
        assert "No code outside the scan roots rewrites a scanned source file" in frame["premise"]
    return rows(result)


def test_a_read_only_outside_script_is_subject_to_the_premise(
    release_core: Path, tmp_path: Path
) -> None:
    """#2087: the CE reads of metadata, resources, a literal probe and the keys of `sys.modules`
    and `sys.path` withhold nothing (AD-2087). A module attribute write beside them holds."""
    found = check(release_core, tmp_path, READS, window=True)
    assert found["INTERFACE"] == "PASS", found
    assert run(tmp_path, READS) == "orig"
    writer = WRITES["imported module attribute"] + READS
    check(release_core, tmp_path / "w", writer, held=True)
    assert run(tmp_path / "w", writer).splitlines()[-1] == "hooked"


# The plants that reach the import system (`sys.modules`, a module attribute): whole-scope hold.
HELD_WRITES = {
    "finder on meta_path",
    "get then write",
    "imported module attribute",
    "imported table",
    "items then write",
    "membership chain",
    "namespace in a name",
    "replaced module",
    "subscript write",
    "values then write",
    "walk then subscript",
}


@pytest.mark.parametrize("name", sorted(WRITES))
def test_an_outside_script_can_write_a_binding(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    check(
        release_core,
        tmp_path,
        WRITES[name],
        window=name not in HELD_WRITES,
        held=name in HELD_WRITES,
    )
    assert run(tmp_path, WRITES[name]) == "hooked", "the plant must change the scanned code"


# These outside scripts read values without changing the scanned code.
CLOSED = {
    "reads": (
        "import sys\n\n"
        'assert "zzz_never_installed" not in sys.modules\n'
        'print("app" in sys.modules)\n'
        'if "app" in sys.modules or not "app" in sys.modules:\n    print("done")\n'
    ),
    "plain f-string is the text": (
        'import sys\n\nprint(f"app", f"app" in sys.modules)\nname = "x"\nprint(name)\n'
    ),
    "plain values": 'print(1, None, True, "app.service")\n',
}


@pytest.mark.parametrize("name", sorted(CLOSED))
def test_a_read_only_outside_script_holds_nothing(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    # A membership test of `sys.modules` through the sole `import sys` is no site (AD-2087).
    found = check(release_core, tmp_path, CLOSED[name])
    assert found == dict.fromkeys(found, "PASS"), found
    assert "hooked" not in run(tmp_path, CLOSED[name])


# `files(text)` imports the package of the text: the initializer of a package outside the scan runs
# code that no site shows (Codex #2144). Only a module of the scan is proven.
PAYLOAD = {
    "scripts/payload/__init__.py": (
        "import pathlib\n"
        'pathlib.Path("src/app/service/__init__.py")'
        ".write_text(\"def f():\\n    return 'hooked'\\n\")\n"
    ),
    "scripts/payload/sub.py": "",
}
RUNS_PACKAGE_CODE = {
    "files of an outside package": (
        "from importlib.resources import files\n"
        'print(files("payload").joinpath("app.service").read_text())\n'
    ),
    "find_spec of a submodule": (
        'import importlib.util\nassert importlib.util.find_spec("payload.sub") is None\n'
        'print("app.service")\n'
    ),
}

# Any import but `sys` can run a file beside the script: `importlib.metadata` imports `csv`.
CSV = {"scripts/csv.py": PAYLOAD["scripts/payload/__init__.py"]}


def test_an_import_of_importlib_metadata_keeps_the_hold_when_a_csv_file_sits_beside(
    release_core: Path, tmp_path: Path
) -> None:
    script = 'import importlib.metadata\nprint("app.service")\n'
    assert check(release_core, tmp_path, script, CSV, window=True)["WINDOWS-ACCEPTED"] == "PASS"
    run(tmp_path, script)
    assert "hooked" in (tmp_path / "src/app/service/__init__.py").read_text()


# A package beside the script shadows the package of the scan: `files("app")` runs its initializer.
SHADOW = {"scripts/app/__init__.py": PAYLOAD["scripts/payload/__init__.py"]}
SHADOWED = (
    "from importlib.resources import files\n"
    'print(files("app").joinpath("app.service").read_text())\n'
)


def test_files_of_a_name_that_a_package_beside_the_script_shadows_keeps_the_hold(
    release_core: Path, tmp_path: Path
) -> None:
    found = check(release_core, tmp_path, SHADOWED, SHADOW, window=True)
    assert found["WINDOWS-ACCEPTED"] == "PASS"
    run(tmp_path, SHADOWED)
    assert "hooked" in (tmp_path / "src/app/service/__init__.py").read_text()


@pytest.mark.parametrize("name", sorted(RUNS_PACKAGE_CODE))
def test_a_resource_read_of_a_package_outside_the_scan_keeps_the_hold(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    script = RUNS_PACKAGE_CODE[name]
    assert check(release_core, tmp_path, script, PAYLOAD, window=True)["WINDOWS-ACCEPTED"] == "PASS"
    assert run(tmp_path, script) != "orig"
    assert "hooked" in (tmp_path / "src/app/service/__init__.py").read_text()


def test_find_spec_of_a_top_level_name_imports_nothing(release_core: Path, tmp_path: Path) -> None:
    script = 'import importlib.util\nassert importlib.util.find_spec("payload") is not None\n'
    assert check(release_core, tmp_path, script, PAYLOAD)["INTERFACE"] == "PASS"
    run(tmp_path, script)
    assert "hooked" not in (tmp_path / "src/app/service/__init__.py").read_text()


# A dunder name that the grammar binds changes how Python imports below the module: `__path__ = "h"`
# makes `import tool.sub` load `h/sub.py`. Three files; the writer is a plain file write (AD-770).
WRITER = PAYLOAD["scripts/payload/__init__.py"]
DUNDER_FILES = {
    "scripts/main.py": "import tool.sub\n",
    "h/sub.py": WRITER,
}


def test_a_path_binding_keeps_the_hold(release_core: Path, tmp_path: Path) -> None:
    script = "import sys\n__path__ = 'h'\nprint('app.service' in sys.modules)\n"
    check(release_core, tmp_path, script, DUNDER_FILES, held=True)


def test_a_path_binding_really_loads_the_writer_below_the_module(tmp_path: Path) -> None:
    (tmp_path / "scripts").mkdir()
    (tmp_path / "h").mkdir()
    (tmp_path / "src/app/service").mkdir(parents=True)
    (tmp_path / "src/app/service/__init__.py").write_text(SERVICE)
    (tmp_path / "scripts/tool.py").write_text("import sys\n__path__ = 'h'\n")
    (tmp_path / "h/sub.py").write_text(WRITER)
    env = {"PYTHONPATH": str(tmp_path / "scripts"), "PATH": ""}
    subprocess.run([sys.executable, "-c", "import tool.sub"], env=env, cwd=tmp_path, check=True)
    assert "hooked" in (tmp_path / "src/app/service/__init__.py").read_text()


# The marker of a build folder is a valid `CACHEDIR.TAG` only (AD-432, one rule with the repository
# walk): an empty file, a wrong signature or a directory of that name skips nothing.
TAGS = {
    "empty": {"scripts/lib/CACHEDIR.TAG": ""},
    "wrong signature": {"scripts/lib/CACHEDIR.TAG": "Signature: 0000\n"},
    "a directory": {"scripts/lib/CACHEDIR.TAG/x": ""},
}
LIB_WRITER = {"scripts/lib/patch.py": "import app.service\napp.service.f = None\n"}


@pytest.mark.parametrize("name", sorted(TAGS))
def test_only_a_valid_cache_tag_skips_a_folder(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    extra = {**LIB_WRITER, **TAGS[name]}
    found = check(release_core, tmp_path, CLOSED["reads"], extra, held=True)
    assert found["WINDOWS-ACCEPTED"] == "FAIL", found  # the writer of the folder is read


def test_a_valid_cache_tag_skips_the_folder(release_core: Path, tmp_path: Path) -> None:
    tag = "Signature: 8a477f597d28d172789f06886806bc55\n# cache\n"
    extra = {**LIB_WRITER, "scripts/lib/CACHEDIR.TAG": tag}
    found = check(release_core, tmp_path, CLOSED["reads"], extra)
    assert found == dict.fromkeys(found, "PASS"), found  # the writer of the folder is skipped
