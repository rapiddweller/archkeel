#!/usr/bin/env bash
# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
#
# `make bench-wheel`: build the release wheel of one commit as the CI wheel job builds it.
# The core is `cargo auditable build --release --locked -p archkeel-core` with the version and the
# macOS deployment target that src/engine/hatch_build.py sets; the wheel bundles that prebuilt core
# and, from #2989 on, its third-party notices. A prebuilt core gets no SBOM. The worktree and the
# wheel stay in the cache for the next run.
# BENCH_BUILD_LOCK names a lock directory: the cargo steps wait for it, so only one build runs.
# Usage: tools/bench/wheel.sh <commit> <cache>
set -euo pipefail
commit=$(git rev-parse --verify "$1^{commit}")
cache=$(mkdir -p "$2" && cd "$2" && pwd)
short=${commit:0:9}
out=$cache/wheels/$short
if ls "$out"/archkeel-*.whl >/dev/null 2>&1; then
  ls "$out"/archkeel-*.whl
  exit 0
fi
src=$cache/worktrees/$short
[ -d "$src" ] || git worktree add -q --detach "$src" "$commit"
test -z "$(git -C "$src" status --porcelain --untracked-files=no)" || { echo "$src has changes" >&2; exit 1; }
cd "$src"
version=$(uv tool run -q --from 'setuptools-scm>=8,<10' python -m setuptools_scm 2>/dev/null | tail -1)
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) export MACOSX_DEPLOYMENT_TARGET=11.0 ;;
  Darwin-x86_64) export MACOSX_DEPLOYMENT_TARGET=10.12 ;;
esac
make studio-ui-assets
if [ -n "${BENCH_BUILD_LOCK:-}" ]; then
  until mkdir "$BENCH_BUILD_LOCK" 2>/dev/null; do sleep 20; done
  trap 'rm -f "$BENCH_BUILD_LOCK/owner"; rmdir "$BENCH_BUILD_LOCK"' EXIT
  echo "$$ bench-wheel $short $(date)" > "$BENCH_BUILD_LOCK/owner"
fi
cd src/engine
release=${CARGO_TARGET_DIR:-$PWD/target}/release
mkdir -p target/release
# A shared CARGO_TARGET_DIR can hold newer artifacts of another worktree: build until the copy
# matches the sources of this worktree.
for attempt in 1 2 3 4; do
  find . -name '*.rs' -not -path './target/*' -exec touch {} +
  ARCHKEEL_VERSION=$version cargo auditable build --release --locked -p archkeel-core
  [ "$release/archkeel-core" -ef target/release/archkeel-core ] || cp "$release/archkeel-core" target/release/archkeel-core
  if ./target/release/archkeel-core --check-build-tree .; then break; fi
  [ "$attempt" -lt 4 ] || { echo "the core does not match $short" >&2; exit 1; }
done
# A commit before #2989 has no notices step: its wheel carries the core and its digest only.
if [ -f about.toml ]; then
  cargo fetch --locked
  targets=$(python3 -c 'import tomllib; print(" ".join("--target " + t for t in tomllib.load(open("deny.toml", "rb"))["graph"]["targets"]))')
  # shellcheck disable=SC2086
  cargo about generate --frozen --fail --manifest-path core/Cargo.toml --config about.toml \
    --output-file target/release/THIRD_PARTY_NOTICES $targets notices.hbs
fi
if [ -n "${BENCH_BUILD_LOCK:-}" ]; then
  rm -f "$BENCH_BUILD_LOCK/owner"; rmdir "$BENCH_BUILD_LOCK"; trap - EXIT
fi
cd "$src"
ARCHKEEL_BUNDLE_NATIVE=$src/src/engine/target/release/archkeel-core uv build -q --wheel --no-sources --out-dir "$out"
ls "$out"/archkeel-*.whl
