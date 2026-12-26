# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the core and the version of this install.

The lookup reads only the directory of this package: the bundled binary with its digest, else the
build output of the checkout that holds this package below `src/`. An installed package has no
checkout. The lookup never reads the scanned project, the current directory or `PATH` (AD-432).
A platform wheel bundles the binary and its digest (AD-436). The digest finds a damaged or wrong
file. It does not stop a party that can write both files. `confirm` checks again immediately before
each start, so the window for a change after the first check is one start, not a whole run. It reads
the binary again only when its file state changed (AD-436). A change between that check and the
start of the process stays open.
"""

import hashlib
import os
import sys
import sysconfig
import time
from dataclasses import dataclass
from email.parser import BytesHeaderParser
from pathlib import Path

from .core_json import CoreError

#: The one command that installs a prebuilt wheel with the core binary (SPOT for runtime texts).
INSTALL_COMMAND = (
    "uv tool install --no-build-package archkeel "
    "--find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build "
    "'archkeel[mcp]>=5.0.0.dev0'"
)


def pip_install_command(python: str) -> str:
    """The prebuilt install for the environment of one interpreter, for one venv."""
    return (
        f"{python} -m pip install --only-binary=archkeel "
        "--find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build "
        "'archkeel[mcp]>=5.0.0.dev0'"
    )


class CoreBinaryNotFound(CoreError):
    """This install has no core binary, so no command can decide."""


def installed_version() -> str:
    """Read the distribution metadata next to a wheel or in an editable install."""
    package_root = Path(__file__).resolve().parents[2]
    for root in (package_root, Path(sysconfig.get_path("purelib"))):
        candidates = list(root.glob("archkeel-*.dist-info/METADATA"))
        if len(candidates) != 1:
            continue
        with candidates[0].open("rb") as stream:
            headers = BytesHeaderParser().parse(stream)
        version = headers.get("Version")
        if isinstance(version, str) and version:
            return version
    return "unknown (source tree; package not built)"


@dataclass(frozen=True, slots=True)
class _FileState:
    """What a write or a replacement of a file changes."""

    device: int
    inode: int
    size: int
    mtime_ns: int
    ctime_ns: int

    @classmethod
    def of(cls, stat: os.stat_result) -> "_FileState":
        return cls(stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns, stat.st_ctime_ns)


# On Windows `st_ctime_ns` is the creation time, so a write can keep each value of the state.
_STATE_SHOWS_A_WRITE = sys.platform != "win32"
# A write in the same clock tick as the hash keeps the change time. No file system tick is longer.
_SETTLED_NS = 2_000_000_000
#: The digest of each binary that this process read, with the file state of that read.
_READ: dict[Path, tuple[_FileState, str]] = {}


def _digest(binary: Path) -> str:
    """The SHA-256 of the binary. An unchanged file state gives the digest of the last read."""
    known = _READ.get(binary)
    if known is not None and known[0] == _FileState.of(binary.stat()):
        return known[1]
    started = time.time_ns()
    with binary.open("rb") as stream:
        before = _FileState.of(os.fstat(stream.fileno()))
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
        after = _FileState.of(os.fstat(stream.fileno()))
    if _STATE_SHOWS_A_WRITE and before == after and started - after.ctime_ns > _SETTLED_NS:
        _READ[binary] = after, digest
    return digest


def _verify(bundled: Path) -> None:
    """Refuse a bundled core binary that is missing or whose digest file does not match it."""
    try:
        recorded = bundled.with_name(bundled.name + ".sha256").read_text(encoding="ascii")
        actual = _digest(bundled)
    except (OSError, UnicodeError) as error:
        raise CoreBinaryNotFound(
            f"the installed core binary or digest is missing: {bundled}"
        ) from error
    if recorded != actual:
        raise CoreError(f"the installed core binary digest does not match: {bundled}")


def confirm(binary: Path) -> None:
    """Check the bundled core again before it starts. A checkout binary has no digest file."""
    if binary.parent.name == "_native":
        _verify(binary)


def locate_core(package: Path | None = None) -> Path:
    """The core binary of this install, verified; never one that the scanned repository selects."""

    package = package or Path(__file__).resolve().parents[1]
    name = "archkeel-core" + (sysconfig.get_config_var("EXE") or "")
    bundled = package / "_native" / name
    if bundled.exists() or bundled.with_name(name + ".sha256").exists():
        _verify(bundled)
        return bundled
    checkout = package.parent.parent
    in_checkout = package.parent.name == "src" and (checkout / "pyproject.toml").is_file()
    if in_checkout and (checkout / "src" / "engine" / "core" / "Cargo.toml").is_file():
        for profile in ("release", "debug"):
            binary = checkout / "src" / "engine" / "target" / profile / name
            if binary.is_file():
                return binary
        raise CoreBinaryNotFound("the core binary is missing; run make core")
    raise CoreBinaryNotFound(
        f"this package holds no core binary; install the prebuilt wheel with `{INSTALL_COMMAND}`, "
        "or run from a source checkout after make core"
    )
