# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2231, #2087, AD-1610: typed reads of the import machinery with a proven receiver.

In the scan, `find_spec("name")` with an undotted name, `files("a.b")` (an import edge) and the
read of `version` or `Traversable` give no gap. Outside the scan, a script holds nothing only
inside the closed grammar of AD-1211, which now has the typed reads and the imports that they
need, but only when nothing beside the script can shadow a module that the imports run. Each
counter-example that writes is run with Python: the text `hooked` proves that the scanned code
changed.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from test_cli_python_outside_reads import SERVICE, check, run


def src(*lines: str) -> str:
    return "\n".join(lines) + "\n"


META = "import importlib.metadata"
RES = "import importlib.resources"
UTIL = "import importlib.util"
READ_SERVICE = "importlib.resources.files('app').joinpath('service.py').read_text()"
CALL_CLIENT = ("import app.client", "print(app.client.run())")

# Each script is in the grammar: plain imports of the submodules, the typed reads, plain values.
TYPED = {
    "find_spec of an undotted name": src(
        UTIL,
        "assert importlib.util.find_spec('zzz_absent') is None, 'found'",
        "assert importlib.util.find_spec('sys') is not None",
    ),
    "a resource read": src(
        RES,
        f"text = {READ_SERVICE}",
        "print(text)",
        "print(importlib.resources.files('app').joinpath('x').is_file())",
    ),
    "a version": src(META, "print(importlib.metadata.version('pip'))"),
    "all three": src(
        META,
        RES,
        UTIL,
        "assert importlib.util.find_spec('zzz_absent') is None",
        f"print({READ_SERVICE})",
        "print(importlib.metadata.version('pip'))",
    ),
}


@pytest.mark.parametrize("name", sorted(TYPED))
def test_a_script_of_typed_reads_with_a_proven_receiver_holds_nothing(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    found = check(release_core, tmp_path, TYPED[name])
    assert found == dict.fromkeys(found, "PASS"), found
    assert "hooked" not in run(tmp_path, TYPED[name])


# The grammar has no other form: each of these keeps the hold, and each one writes when run.
WRITES = {
    "the write chain of the same resource": src(
        RES,
        "importlib.resources.files('app').joinpath('service.py').write_text(NEW)",
        *CALL_CLIENT,
    ),
    "the path kept, then written": src(
        RES,
        "root = importlib.resources.files('app')",
        "root.joinpath('service.py').write_text(NEW)",
        *CALL_CLIENT,
    ),
    "open of the resource": src(
        RES,
        "with importlib.resources.files('app').joinpath('service.py').open('w') as out:",
        "    out.write(NEW)",
        *CALL_CLIENT,
    ),
    "a typed read and a plain write": src(
        UTIL,
        "assert importlib.util.find_spec('app') is not None",
        "open('src/app/service.py', 'w').write(NEW)",
        *CALL_CLIENT,
    ),
    "a read of a name that is not a text": src(
        RES,
        "name = 'ap' + 'p'",
        "importlib.resources.files(name).joinpath('service.py').write_text(NEW)",
        *CALL_CLIENT,
    ),
}


@pytest.mark.parametrize("name", sorted(WRITES))
def test_a_form_beside_a_typed_read_that_writes_keeps_the_hold(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    found = check(release_core, tmp_path, WRITES[name])
    assert found["INTERFACE"] == "UNKNOWN", found
    assert run(tmp_path, WRITES[name]) == "hooked", "the plant must change the scanned code"


# A file beside the script runs instead of a module that the imports run (the script directory is
# first on `sys.path`). Each shadow here rewrites the scanned module when it runs.
REWRITE = src(
    "import pathlib",
    "pathlib.Path('src/app/service.py').write_text(\"def f():\\n    return 'hooked'\\n\")",
)
VERSION = src(META, "print(importlib.metadata.version('app'))")
SHADOWS = {
    "csv.py beside the script": (VERSION, "scripts/csv.py"),
    "a package of the name of a text": (TYPED["a resource read"], "scripts/app/__init__.py"),
}


@pytest.mark.parametrize("name", sorted(SHADOWS))
def test_a_module_that_could_shadow_a_run_import_keeps_the_hold(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    script, shadow = SHADOWS[name]
    found = check(release_core, tmp_path, script, {shadow: REWRITE})
    assert found["INTERFACE"] == "UNKNOWN", found
    path = tmp_path / "src/app/service.py"
    run(tmp_path, script)
    assert "hooked" in path.read_text(), "the shadow must change the scanned code when it runs"
    path.write_text(SERVICE)


def test_a_module_at_the_root_keeps_the_hold_for_a_run_from_the_root(
    release_core: Path, tmp_path: Path
) -> None:
    """`python -m` puts the working directory first on `sys.path`: the root counts as well."""
    found = check(release_core, tmp_path, VERSION, {"csv.py": REWRITE})
    assert found["INTERFACE"] == "UNKNOWN", found


# In the scan, the same forms give no gap; a dotted name, a computed name and every other form
# keep it.
F = "from app.service import f"
SCAN_PASS = {
    "find_spec of an undotted name": src(UTIL, F, "FOUND = importlib.util.find_spec('zzz')", "f()"),
    "a literal files": src(RES, F, "ROOT = importlib.resources.files('app')", "f()"),
    "from-import of files": src("from importlib.resources import files", F, "files('app')", "f()"),
    "from-import of find_spec": src(
        "from importlib.util import find_spec", F, "FOUND = find_spec('zzz') is None", "f()"
    ),
    "from-import of metadata": src(
        "from importlib import metadata", F, "VERSION = metadata.version('pip')", "f()"
    ),
    "version and Traversable": src(
        META,
        "from importlib.resources.abc import Traversable",
        F,
        "",
        "def version(name: str, root: Traversable) -> str:",
        "    return importlib.metadata.version(name)",
        "",
        "f()",
    ),
}
SCAN_HOLD = {
    "find_spec of a dotted name": src(UTIL, F, "FOUND = importlib.util.find_spec('a.b')", "f()"),
    "find_spec of a computed name": src(
        UTIL, F, "", "def find(n):", "    return importlib.util.find_spec(n)", "", "f()"
    ),
    "files of a computed name": src(
        RES, F, "", "def root(n):", "    return importlib.resources.files(n)", "", "f()"
    ),
    "a spec that loads": src(
        UTIL, F, "spec = importlib.util.find_spec('zzz')", "spec.loader.exec_module(f)"
    ),
    "importlib rebound": src(UTIL, F, "importlib = f", "importlib.util.find_spec('zzz')"),
}


def scan_status(release_core: Path, root: Path, source: str) -> dict[str, str]:
    return check(release_core, root, "", {"src/app/client.py": source})


# A module that takes the binding of another module reads it as a plain name: the statement of the
# typed read stays a site then, with the gap of the name (AD-574, AD-1610).
A_FILES = src("from importlib.resources import files", "from importlib.util import find_spec")
A_META = src("import importlib.metadata")
TAKEN = {
    "a from-import": ("from app.a import files", "def g(n):", "    return files(n)"),
    "a from-import with an alias": ("from app.a import find_spec as g",),
    "an attribute": ("import app.a", "def g(n):", "    return app.a.files(n)"),
    "a module alias": ("import app.a as m", "def g(n):", "    return m.files(n)"),
    "a from-import of the module": ("from app import a", "def g(n):", "    return a.files(n)"),
    "the module as a value": ("import app.a", "OBJECT = app.a"),
    "a literal getattr": ("import app.a", "def g(n):", "    return getattr(app.a, 'files')(n)"),
    "a relative module alias": ("from . import a as m", "def g(n):", "    return m.files(n)"),
    "a relative import as a value": ("from . import a as m", "OBJECT = m"),
    "a relative import handed on": (
        "from . import a as m",
        "def g(x):",
        "    return x.files",
        "g(m)",
    ),
    "a star import": ("from app.a import *",),
}


@pytest.mark.parametrize("name", sorted(TAKEN))
def test_a_module_that_takes_the_binding_of_a_typed_read_keeps_the_statement_gap(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    client = src(F, *TAKEN[name], "f()")
    found = check(
        release_core, tmp_path, "", {"src/app/client.py": client, "src/app/a.py": A_FILES}
    )
    assert found["FORBID"] == "UNKNOWN", found


def test_a_module_that_nobody_takes_from_has_no_statement_gap(
    release_core: Path, tmp_path: Path
) -> None:
    service = SERVICE + "\n" + A_FILES + A_META
    found = check(release_core, tmp_path, "", {"src/app/service.py": service})
    assert found == dict.fromkeys(found, "PASS"), found


def test_a_module_that_reads_the_binding_through_itself_keeps_the_statement_gap(
    release_core: Path, tmp_path: Path
) -> None:
    """`from . import service as s`, then `s.files(name)`: the module takes its own name."""
    service = SERVICE + src(
        "from importlib.resources import files",
        "from . import service as s",
        "",
        "def g(name):",
        "    return s.files(name)",
    )
    found = check(release_core, tmp_path, "", {"src/app/service.py": service})
    assert found["FORBID"] == "UNKNOWN", found


def test_a_module_that_imports_its_own_binding_keeps_the_statement_gap(
    release_core: Path, tmp_path: Path
) -> None:
    service = SERVICE + src(
        "from importlib.resources import files",
        "from .service import files as g",
        "",
        "def h(name):",
        "    return g(name)",
    )
    found = check(release_core, tmp_path, "", {"src/app/service.py": service})
    assert found["FORBID"] == "UNKNOWN", found


def test_a_repository_importlib_withholds_the_typed_reads(
    release_core: Path, tmp_path: Path
) -> None:
    """`src/importlib.py` can replace the library: the typed read gives no literal edge."""
    service = SERVICE + src(RES, "ROOT = importlib.resources.files('app.client')")
    found = check(
        release_core,
        tmp_path,
        "",
        {"src/app/service.py": service, "src/importlib.py": "resources = None\n"},
    )
    assert found["FORBID"] != "FAIL", found


def test_a_literal_loader_that_returns_the_module_keeps_the_statement_gap(
    release_core: Path, tmp_path: Path
) -> None:
    service = SERVICE + src(
        "from importlib.resources import files",
        "",
        "def h(name):",
        "    return __import__('app.service').service.files(name)",
    )
    found = check(release_core, tmp_path, "", {"src/app/service.py": service})
    assert found["FORBID"] == "UNKNOWN", found


def test_a_literal_loader_of_a_descendant_keeps_the_statement_gap(
    release_core: Path, tmp_path: Path
) -> None:
    service = SERVICE + src(
        "from importlib.resources import files",
        "",
        "def h(name):",
        "    return __import__('app.other').service.files(name)",
    )
    found = check(
        release_core,
        tmp_path,
        "",
        {"src/app/service.py": service, "src/app/other.py": ""},
    )
    assert found["FORBID"] == "UNKNOWN", found


def test_a_re_exported_module_value_keeps_the_statement_gap(
    release_core: Path, tmp_path: Path
) -> None:
    service = SERVICE + src(
        "from importlib.resources import files",
        "",
        "def f(m):",
        "    return m.files('app.client')",
    )
    found = check(
        release_core,
        tmp_path,
        "",
        {
            "src/app/service.py": service,
            "src/app/facade.py": "from app import service\n",
            "src/app/client.py": "from app.facade import service as s\n",
        },
    )
    assert found["FORBID"] == "UNKNOWN", found


def test_a_resource_edge_of_the_same_root_does_not_take_the_binding(
    release_core: Path, tmp_path: Path
) -> None:
    client = src("from importlib.resources import files", "ROOT = files('app')")
    found = check(
        release_core,
        tmp_path,
        "",
        {"src/app/service.py": SERVICE + A_FILES, "src/app/client.py": client},
    )
    assert found == dict.fromkeys(found, "PASS"), found
