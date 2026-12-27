# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Put the core into a platform wheel, and refuse a wheel without it (AD-436).

`ARCHKEEL_BUNDLE_NATIVE` selects the binary. `1` builds `archkeel-core` with `cargo auditable`
from `src/engine/` and adds its CycloneDX SBOM and third-party notices. An absolute path
bundles that prebuilt core and the notices supplied next to it.
Without the variable the hook refuses the build: a package without the core refuses each run.
An editable install bundles nothing, because the shell finds the build output of the checkout.
"""

from __future__ import annotations

import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import sysconfig
import tempfile
import tomllib
import zipfile
from collections.abc import Iterable, Iterator
from pathlib import Path
from typing import Any
from urllib.parse import quote
from urllib.request import urlopen

# The checksum of a crate by its name, version and source.
Checksums = dict[tuple[str, str, str], str]

REQUEST = "ARCHKEEL_BUNDLE_NATIVE"
BINARY = "archkeel-core"
PACKAGE_DATA = "archkeel/_native"
NOTICES = "THIRD_PARTY_NOTICES"
PYREFLY_VERSION = "1.5.3"
PYREFLY_WHEELS = {
    "macosx_10_12_x86_64": (
        "macosx_10_12_x86_64",
        "e5/77/9fc64a0fc287ce5fbd4f41fb4a281f996cb6dabf5780e614e6d342ce4d9e",
        "906d8eef3c02c3b0663755208acf60ef289a5191d7cadfc77e06b88f580fa65d",
    ),
    "macosx_11_0_arm64": (
        "macosx_11_0_arm64",
        "0a/f3/a73b59215bfce2013b620aaa421f8c87dd5fcb91a3e5a9edfe47ff73751b",
        "7851870a932bac8d3db37ffc3da56ed3a817c9a577bbb3cd6a36d1ec3687b116",
    ),
    "manylinux_x86_64": (
        "manylinux2014_x86_64.manylinux_2_17_x86_64",
        "c9/2e/d210f13b876f9331754decc79737795a9079dfc5e57ed186ea7a63885302",
        "207bd2875664e8c124c6dad1d1b5dbba2455b5a3e66a88aa615ff80ef7d22ed6",
    ),
    "manylinux_aarch64": (
        "manylinux2014_aarch64.manylinux_2_17_aarch64",
        "8b/05/34e2c9c49a33810cf34a36d6a2160a54243ca3fd242824ced649eb4ef7ef",
        "1ab1da13f0d66deea53fec30bdf5c03de6f5e3be3f9c077ac872f6abb3c6e1e0",
    ),
    "musllinux_x86_64": (
        "musllinux_1_2_x86_64",
        "de/9c/22f2635174186db81fb9e005cdc20054ff7e5e156b10d43857d1538a04ab",
        "e36ce20f738b7a05636ad882ff09ec13cba34721fd2f2ab99be73e2d1e28311c",
    ),
}
# The minimum macOS of a binary is the default deployment target of Rust for its architecture.
MACOS = {"x86_64": "10.12", "arm64": "11.0"}
LINUX = re.compile(r"(manylinux_\d+_\d+_(?:x86_64|aarch64)|musllinux_\d+_\d+_x86_64)")
GIT_SOURCE = re.compile(r"(git\+https://[^?#]+)(?:\?[^#]*)?#([0-9a-f]{40})")
SUPPORTED = "macOS x86_64 and arm64, manylinux x86_64 and aarch64, and musllinux x86_64"
NO_CORE = (
    f"A wheel of archkeel must carry the core binary {BINARY}, and this build has none. "
    "Install the prebuilt wheel instead: "
    "`uv tool install --no-build-package archkeel "
    "--find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build "
    "'archkeel>=5.0.0.dev0'`. "
    "To build a wheel in a source checkout, run `make build` there. "
    f"On a supported host, set {REQUEST} to the absolute path of a prebuilt core "
    f"with {NOTICES} next to it. "
    f"Platform wheels exist for {SUPPORTED}."
)
NO_WINDOWS = "ArchKeel 5.0 has no Windows build. Use WSL, or install `archkeel==4.0.1`."

ASSETS = Path("src/archkeel/cli/assets")
# A file that only a finished `npm ci` leaves: an interrupted install leaves `node_modules` alone.
# Both belong to devDependencies, which the Studio generators need.
INSTALLED = {
    Path("src/studio"): Path("node_modules/json-schema-to-typescript/package.json"),
    Path("tools/browser-runtime"): Path("node_modules/typescript/lib/typescript.js"),
}


def _wheel_platform(platform: str) -> str | None:
    macos = re.fullmatch(r"macosx_\d+_\d+_(\w+)", platform)
    if macos and macos[1] in MACOS:
        return f"macosx_{MACOS[macos[1]].replace('.', '_')}_{macos[1]}"
    # The glibc or musl version of the build host is the minimum version of the binary.
    if LINUX.fullmatch(platform) or platform == "win_amd64":
        return platform
    return None


def _unsupported(platform: str) -> ValueError:
    return ValueError(f"No {BINARY} for {platform}. Supported: {SUPPORTED}.")


def wheel_tag(platform: str) -> str:
    """Give the wheel tag for a supported platform tag of the build host."""
    wheel = _wheel_platform(platform)
    if wheel is None:
        raise _unsupported(repr(platform))
    return f"py3-none-{wheel}"


def host_platform(tags: Iterable[str]) -> str:
    """Give the first supported tag of `packaging.tags.platform_tags()`.

    packaging 26 yields the generic `linux_<arch>` before `manylinux_<glibc>_<arch>`, and it
    yields the newest glibc version first, so the first supported tag is the most specific one.
    """
    listed = tuple(tags)
    supported = [tag for tag in listed if _wheel_platform(tag) is not None]
    if not supported:
        raise _unsupported(repr(listed[0]) if listed else "this host")
    return supported[0]


def _platform_tags() -> Iterator[str]:
    # Hatchling depends on packaging, so the build environment has it.
    from packaging.tags import platform_tags

    return platform_tags()


def studio_assets(root: Path) -> list[str]:
    """Give the Studio assets that `[tool.hatch.build].artifacts` declares, relative to ASSETS."""
    project = tomllib.loads((root / "pyproject.toml").read_text(encoding="utf-8"))
    artifacts: list[str] = project["tool"]["hatch"]["build"]["artifacts"]
    prefix = f"/{ASSETS.as_posix()}/"
    return [artifact.removeprefix(prefix) for artifact in artifacts if artifact.startswith(prefix)]


def ensure_studio_assets(root: Path) -> None:
    """Build the Studio assets when a clean checkout lacks them, or refuse the wheel (#2639).

    Git ignores the assets, but the wheel must carry them: `archkeel studio` needs them. The
    one owner of the build is tools/studio_ui.py.
    """
    wanted = studio_assets(root)
    missing = [name for name in wanted if not (root / ASSETS / name).is_file()]
    if not missing:
        return
    studio, builder = root / "src" / "studio", root / "tools" / "studio_ui.py"
    if (studio / "package.json").is_file() and builder.is_file():
        npm, node = shutil.which("npm"), shutil.which("node")
        if npm is None or node is None:
            raise ValueError(
                f"The wheel needs the Studio assets {', '.join(missing)}. Install Node.js 22 "
                "to build them, or build the wheel from a checkout that has them."
            )
        # The Studio generators import the pinned TypeScript of tools/browser-runtime.
        for package, marker in INSTALLED.items():
            directory = root / package
            if (directory / "package.json").is_file() and not (directory / marker).is_file():
                # NODE_ENV=production would skip the devDependencies that the generators need.
                subprocess.run(
                    [npm, "ci", "--prefix", str(directory), "--include=dev"]
                    + ["--no-audit", "--no-fund"],
                    stdout=sys.stderr,
                    check=True,
                )
        environment = {**os.environ, "PYTHONPATH": str(root / "src")}
        subprocess.run(
            [sys.executable, str(builder)], env=environment, stdout=sys.stderr, check=True
        )
    missing = [name for name in wanted if not (root / ASSETS / name).is_file()]
    if missing:
        raise ValueError(
            f"A wheel of archkeel must carry the Studio assets, and {root / ASSETS} lacks "
            f"{', '.join(missing)}. Run `make studio-ui-generate` in a checkout, then build again."
        )


def bundle(
    root: Path, version: str, request: str, build_data: dict[str, Any], platform: str = ""
) -> None:
    """Change `build_data` of hatchling so that the wheel carries the core and its digest."""
    if not request:
        raise ValueError(NO_CORE)
    tag = wheel_tag(platform or host_platform(_platform_tags()))
    name = BINARY + (".exe" if tag.endswith("win_amd64") else "")
    native = root / "src" / "engine"
    if request == "1":
        binary = _cargo_build(root, version, tag) / name
    else:
        binary = _prebuilt(request)
    notices = binary.with_name(NOTICES)
    if request == "1":
        _write_notices(native, notices)
    elif not notices.is_file() or notices.stat().st_size == 0:
        raise ValueError(f"A prebuilt wheel needs {NOTICES} next to the core: {notices}")
    build_data["pure_python"] = False
    build_data["tag"] = tag
    if request == "1":
        build_data["sbom_files"].append(str(_write_sbom(native, binary, version)))
    build_data["force_include"][str(binary)] = f"{PACKAGE_DATA}/{name}"
    build_data["force_include"][str(notices)] = f"archkeel/{NOTICES}"
    # The shell starts the core only when its file has this digest (AD-432).
    digest = _write_digest(root, binary)
    build_data["force_include"][str(digest)] = f"{PACKAGE_DATA}/{name}.sha256"
    resolver = stage_pyrefly(native / ".digests" / tag, tag)
    if resolver is not None:
        executable, licence, sbom = resolver
        build_data["force_include"][str(executable)] = f"{PACKAGE_DATA}/pyrefly"
        digest = _write_digest(root, executable)
        build_data["force_include"][str(digest)] = f"{PACKAGE_DATA}/pyrefly.sha256"
        build_data["force_include"][str(licence)] = f"{PACKAGE_DATA}/pyrefly.LICENSE"
        build_data["sbom_files"].append(str(sbom))


def stage_pyrefly(destination: Path, tag: str) -> tuple[Path, Path, Path] | None:
    """Extract the approved upstream binary, licence and SBOM at build time."""
    platform = tag.removeprefix("py3-none-")
    if platform == "win_amd64":
        return None
    linux = re.fullmatch(r"(manylinux|musllinux)_\d+_\d+_(x86_64|aarch64)", platform)
    key = f"{linux[1]}_{linux[2]}" if linux else platform
    upstream_tag, prefix, digest = PYREFLY_WHEELS[key]
    package = f"pyrefly-{PYREFLY_VERSION}"
    local = os.environ.get("ARCHKEEL_PYREFLY_WHEEL")
    if local:
        wheel = Path(local).read_bytes()
    else:
        url = f"https://files.pythonhosted.org/packages/{prefix}/{package}-py3-none-{upstream_tag}.whl"
        with urlopen(url, timeout=30) as response:
            wheel = response.read(32 * 1024 * 1024)
    if hashlib.sha256(wheel).hexdigest() != digest:
        raise ValueError(f"{package} wheel checksum does not match the pin for {platform}.")
    destination.mkdir(parents=True, exist_ok=True)
    with (
        zipfile.ZipFile(io.BytesIO(wheel)) as archive,
        tempfile.TemporaryDirectory(dir=destination) as staging,
    ):
        payload = Path(staging)
        paths = []
        for member, name in (
            (f"{package}.data/scripts/pyrefly", "pyrefly"),
            (f"{package}.dist-info/licenses/LICENSE", "pyrefly.LICENSE"),
            (f"{package}.dist-info/sboms/pyrefly.cyclonedx.json", "pyrefly.cdx.json"),
        ):
            target = payload / name
            target.write_bytes(archive.read(member))
            if name == "pyrefly":
                target.chmod(0o755)
            path = destination / name
            target.replace(path)
            paths.append(path)
        executable, licence, sbom = paths
    return executable, licence, sbom


def _write_digest(root: Path, binary: Path) -> Path:
    """Write the SHA-256 of a binary, in hexadecimal, to a file that the wheel carries."""
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    directory = root / "src" / "engine" / ".digests"
    directory.mkdir(parents=True, exist_ok=True)
    # The digest names the file, so two builds at the same time cannot change the record of each
    # other.
    record = directory / f"{digest}.sha256"
    record.write_text(digest, encoding="ascii")
    return record


def _prebuilt(request: str) -> Path:
    binary = Path(request)
    # A relative path is unclear: a wheel built from the sdist runs in a temporary directory.
    if not binary.is_absolute():
        raise ValueError(f"{REQUEST} must be an absolute path or 1, not {request!r}.")
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise ValueError(f"{REQUEST}={request} is not an executable file.")
    return binary


def build_environment(version: str, tag: str) -> dict[str, str]:
    environment = {**os.environ, "ARCHKEEL_VERSION": version}
    macos = re.fullmatch(r"py3-none-macosx_(\d+)_(\d+)_\w+", tag)
    if macos:
        environment["MACOSX_DEPLOYMENT_TARGET"] = f"{macos[1]}.{macos[2]}"
    if tag.startswith("py3-none-manylinux"):
        # The C grammar parser needs `le16toh`. The headers of glibc before 2.19 declare it only
        # for `_BSD_SOURCE`, which the strict `_POSIX_C_SOURCE` of its build script turns off.
        flags = environment.get("CFLAGS", "")
        environment["CFLAGS"] = f"{flags} -D_BSD_SOURCE".strip()
    return environment


def _cargo_build(root: Path, version: str, tag: str) -> Path:
    native = root / "src" / "engine"
    if not (native / "Cargo.toml").is_file():
        raise ValueError(
            f"{REQUEST}=1 builds from a checkout, and {root} has no src/engine/Cargo.toml. "
            "Give the absolute path of a prebuilt core."
        )
    cargo = shutil.which("cargo")
    if cargo is None:
        raise ValueError(f"{REQUEST}=1 needs cargo. Install Rust or give a prebuilt core.")
    if shutil.which("cargo-auditable") is None:
        raise ValueError(f"{REQUEST}=1 needs cargo-auditable. Run make native-tools.")
    if shutil.which("cargo-about") is None:
        raise ValueError(f"{REQUEST}=1 needs cargo-about. Run make cargo-about-install.")
    environment = build_environment(version, tag)
    target = native / "target"
    # The working directory selects the toolchain that src/engine/rust-toolchain.toml pins.
    # cargo auditable records the crates in the `.dep-v0` section for `cargo audit bin`.
    subprocess.run(
        [
            cargo,
            "auditable",
            "build",
            "--release",
            "--locked",
            "-p",
            BINARY,
            "--target-dir",
            str(target),
        ],
        cwd=native,
        env=environment,
        stdout=sys.stderr,
        check=True,
    )
    return target / "release"


def _write_notices(native: Path, notices: Path) -> None:
    """Render the locked dependency notices for all supported wheel targets."""
    cargo = shutil.which("cargo") or "cargo"
    targets = tomllib.loads((native / "deny.toml").read_text(encoding="utf-8"))["graph"]["targets"]
    # Cargo fetches source archives. Cargo-about then reads only the resulting local files.
    subprocess.run([cargo, "fetch", "--locked"], cwd=native, stdout=sys.stderr, check=True)
    with tempfile.TemporaryDirectory(dir=notices.parent) as directory:
        output = Path(directory) / NOTICES
        command = [
            cargo,
            "about",
            "generate",
            "--frozen",
            "--fail",
            "--manifest-path",
            str(native / "core" / "Cargo.toml"),
            "--config",
            "about.toml",
            "--output-file",
            str(output),
        ]
        for target in targets:
            command.extend(("--target", target))
        subprocess.run([*command, "notices.hbs"], cwd=native, stdout=sys.stderr, check=True)
        output.replace(notices)


def _write_sbom(native: Path, binary: Path, version: str) -> Path:
    cargo = shutil.which("cargo") or "cargo"
    host = _run([cargo, "-vV"], native).split("host: ", 1)[1].split()[0]
    # The crates of the build host only: a crate for another platform is not in the binary.
    metadata = json.loads(
        _run(
            [cargo, "metadata", "--locked", "--format-version", "1", "--filter-platform", host],
            native,
        )
    )
    lock = tomllib.loads((native / "Cargo.lock").read_text(encoding="utf-8"))
    checksums = {
        (crate["name"], crate["version"], crate["source"]): crate["checksum"]
        for crate in lock["package"]
        if "checksum" in crate
    }
    sbom = binary.with_name(f"{binary.stem}.cdx.json")
    text = json.dumps(
        cyclonedx(metadata, checksums, version, binary.stem), indent=2, sort_keys=True
    )
    sbom.write_text(text + "\n", encoding="utf-8")
    return sbom


def _run(command: list[str], cwd: Path) -> str:
    # Cargo prints UTF-8; the Windows locale code page (cp1252) cannot decode every byte of it.
    return subprocess.run(
        command, cwd=cwd, capture_output=True, text=True, encoding="utf-8", check=True
    ).stdout


def cyclonedx(
    metadata: dict[str, Any], checksums: Checksums, version: str, application: str = BINARY
) -> dict[str, Any]:
    """Give a CycloneDX 1.6 SBOM of the crates that the binary links (PEP 770).

    The SBOM follows the normal dependencies from the binary: build and test crates are not in it.
    A workspace crate has the version of the wheel, as the binary reports. A crates.io crate has
    its package URL and the SHA-256 from Cargo.lock. The package URL of a Git crate names its
    commit. The SBOM has no time and no local path, so the same sources give the same bytes.
    """
    packages = {package["id"]: package for package in metadata["packages"]}
    edges = {
        node["id"]: sorted(
            {dep["pkg"] for dep in node["deps"] if any(k["kind"] is None for k in dep["dep_kinds"])}
        )
        for node in metadata["resolve"]["nodes"]
    }
    (root,) = (key for key, package in packages.items() if package["name"] == application)
    linked, pending = {root}, [root]
    while pending:
        for dependency in edges[pending.pop()]:
            if dependency not in linked:
                linked.add(dependency)
                pending.append(dependency)
    crates = {key: _component(packages[key], checksums, version) for key in linked}
    crates[root]["type"] = "application"
    refs = {key: crate["bom-ref"] for key, crate in crates.items()}
    if len(set(refs.values())) != len(refs):
        raise ValueError("Two crates of the SBOM have the same reference.")
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {"component": crates[root]},
        "components": sorted(
            (crates[key] for key in linked - {root}), key=lambda component: component["bom-ref"]
        ),
        "dependencies": sorted(
            (
                {"ref": refs[key], "dependsOn": sorted(refs[item] for item in edges[key])}
                for key in linked
            ),
            key=lambda dependency: dependency["ref"],
        ),
    }


def _component(package: dict[str, Any], checksums: Checksums, version: str) -> dict[str, Any]:
    name, crate_version, license = package["name"], package["version"], package["license"]
    if not license:
        raise ValueError(f"The crate {name} {crate_version} has no license.")
    # cargo still accepts the old form `MIT/Apache-2.0`; SPDX writes it with OR.
    licenses = [{"expression": re.sub(r"\s*/\s*", " OR ", license)}]
    component: dict[str, Any] = {
        "type": "library",
        "bom-ref": name,
        "name": name,
        "version": version,
        "licenses": licenses,
    }
    if (source := package["source"]) is None:
        return component
    purl = f"pkg:cargo/{name}@{crate_version}"
    # Cargo.lock has no checksum for a Git crate: the full commit pins its source.
    if git := GIT_SOURCE.fullmatch(source):
        purl += "?vcs_url=" + quote(f"{git[1]}@{git[2]}", safe="")
    elif checksum := checksums.get((name, crate_version, source)):
        component["hashes"] = [{"alg": "SHA-256", "content": checksum}]
    else:
        raise ValueError(f"The crate {name} {crate_version} has no checksum in Cargo.lock.")
    return {**component, "bom-ref": purl, "version": crate_version, "purl": purl}


def get_build_hook() -> type:
    # Hatchling calls this function, so the tests can import this file without hatchling.
    from hatchling.builders.config import BuilderConfig
    from hatchling.builders.hooks.plugin.interface import BuildHookInterface

    class CoreHook(BuildHookInterface[BuilderConfig]):
        def initialize(self, version: str, build_data: dict[str, Any]) -> None:
            # An editable install never builds or bundles the binary.
            if version != "editable":
                request = os.environ.get(REQUEST, "")
                try:
                    if sys.platform == "win32":  # The Windows code stays for 5.1.
                        raise ValueError(NO_WINDOWS)
                    if request:
                        ensure_studio_assets(Path(self.root))
                    bundle(Path(self.root), self.metadata.version, request, build_data)
                except (ValueError, subprocess.CalledProcessError) as error:
                    # One line for the user: a traceback of the hook helps nobody (#1313).
                    raise SystemExit(f"archkeel: {error}") from None

    return CoreHook


if __name__ == "__main__":
    host = sysconfig.get_platform().replace("-", "_").replace(".", "_")
    if sys.platform == "linux":
        arch = host.removeprefix("linux_")
        try:
            glibc = os.confstr("CS_GNU_LIBC_VERSION")
        except ValueError:
            glibc = None
        host = f"manylinux_2_17_{arch}" if glibc else f"musllinux_1_2_{arch}"
    stage_pyrefly(Path(sys.argv[1]), wheel_tag(host))
