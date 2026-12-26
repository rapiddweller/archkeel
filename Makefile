.DEFAULT_GOAL := check
MAKEFILE_DIR := $(dir $(lastword $(MAKEFILE_LIST)))
include $(MAKEFILE_DIR)tools/full.mk
UV ?= uv
DART_EXECUTABLE ?= dart
FLUTTER_EXECUTABLE ?= flutter

# AD-1060: a CI log has no per-crate lines of a successful cargo build. Warnings and errors stay.
# GitHub Actions sets CI.
ifdef CI
export CARGO_TERM_PROGRESS_WHEN := never
export CARGO_TERM_QUIET := true
endif

.PHONY: native-test-compiler type-reach-setup gate full-test ci ci-check ci-core-check ci-pr-check ci-pr-static decision-index fast-test pr-native-lint pr-gate pr-gate-report pr-precheck pr-selected-test ci-artifacts-clean check test typescript-compiler-check lint typecheck flutter-demo-check compass-pinned-build plugin plugin-release build sdist smoke release-check studio-ui-install studio-typecheck studio-ui-generate studio-ui-check studio-ui-assets core core-run runner-tests native-check native-test native-fmt native-driver-fmt native-clippy native-clippy-min native-clippy-features native-deny self-check self-check-run native-report rustc-facts-e2e rustc-facts-clippy native-tools cargo-deny-install cargo-auditable-install cargo-about-install native-wheel report-gallery

# These stages consume the previous stage's success, even with make -j.
.NOTPARALLEL: gate full-test release-check ci ci-check ci-core-check ci-pr-check ci-pr-static pr-gate schemas

GENERATED_SCHEMAS := \
	schema/archkeel-contract-6.schema.json \
	schema/archkeel-edit-outcomes-1.json \
	schema/archkeel-core-contract-2.schema.json \
	schema/archkeel-core-frame-2.schema.json \
	schema/archkeel-core-refusal-1.schema.json \
	src/engine/facts/schema/archkeel-facts-15.schema.json \
	src/engine/facts/schema/archkeel-request.schema.json
HANDWRITTEN_SCHEMAS := schema/studio-map-page.schema.json schema/studio-proposals.schema.json

.PHONY: schemas schema-inventory $(GENERATED_SCHEMAS)

schema-inventory:
	@printf '%s\n' $(GENERATED_SCHEMAS) $(HANDWRITTEN_SCHEMAS)

schemas: $(GENERATED_SCHEMAS) src/archkeel/exchange/store_schema.py studio-ui-generate

schema/archkeel-contract-6.schema.json:
	cd src/engine && ARCHKEEL_CONTRACT_SCHEMA_OUT="$(CURDIR)/$@" cargo test --locked -p archkeel-contract --lib -- --ignored write_the_contract_schema

schema/archkeel-edit-outcomes-1.json:
	cd src/engine && cargo test --locked -p archkeel-core --bin archkeel-core -- --ignored write_outcomes_file

schema/archkeel-core-contract-2.schema.json:
	cd src/engine && cargo test --locked -p archkeel-core --bin archkeel-core -- --ignored write_contract_schema

schema/archkeel-core-frame-2.schema.json:
	cd src/engine && cargo test --locked -p archkeel-core --bin archkeel-core -- --ignored write_the_frame_schema

schema/archkeel-core-refusal-1.schema.json:
	cd src/engine && cargo test --locked -p archkeel-core --bin archkeel-core -- --ignored write_the_refusal_schema

src/engine/facts/schema/archkeel-facts-15.schema.json:
	cd src/engine && cargo test --locked -p archkeel-facts --lib -- --ignored write_the_schema

src/engine/facts/schema/archkeel-request.schema.json:
	cd src/engine && cargo test --locked -p archkeel-facts --lib -- --ignored write_the_request_schema

src/archkeel/exchange/store_schema.py:
	cd src/engine && cargo test --locked -p archkeel-store --test schema_tests -- --ignored write_store_schema

ci: ci-check

ci-check: ci-artifacts-clean ci-core-check self-check

ci-pr-check: pr-gate

ci-pr-static: lint typecheck

studio-ui-install:
	npm ci --prefix src/studio --no-audit --no-fund
	npm ci --prefix tools/browser-runtime --no-audit --no-fund

studio-typecheck: studio-ui-install
	cd src/engine && cargo test --locked -p archkeel-typescript-collector studio_typecheck -- --ignored

studio-ui-generate: studio-ui-install
	$(UV) run --locked python tools/studio_ui.py

studio-ui-check: studio-typecheck
	$(UV) run --locked python tools/studio_ui.py --check

# Linux wheel jobs build the platform-independent assets before entering the wheel image.
studio-ui-assets:
	@$(UV) run --locked --no-sync python -c \
		'from tools.studio_ui import assets_are_current; raise SystemExit(not assets_are_current())' \
		|| $(MAKE) studio-ui-generate

# AD-752: the index of the decision records is generated from the files, not committed.
decision-index:
	@mkdir -p test-artifacts
	$(UV) run --locked python tools/decision_index.py --write test-artifacts/decision-index.md

# AD-674: the fast tests (everything but tools/areas.py SLOW_FILES). The main tier runs one area in each
# job (AREA=...); the PR tier runs the areas that the change selects (make pr-gate). An area that
# holds no test after the marker filter fails (AD-1250).
FAST_TEST = ARCHKEEL_REQUIRE_PREBUILT=1 $(UV) run --locked python -m pytest -n 4 --dist=loadgroup --max-worker-restart=0 \
	-q --tb=short -rfEs --durations=10 --junitxml=test-artifacts/pytest/fast.xml

fast-test: core runner-tests
	$(FAST_TEST) -m 'not native_wheel and not slow' $(if $(AREA),--area="$(AREA)",)


.PHONY: test-mcp-httpx test-mcp-code
test-mcp-code: core
	ARCHKEEL_REQUIRE_PREBUILT=1 ARCHKEEL_ALLOW_BUILD=1 \
	$(UV) run --locked --extra mcp python -m pytest -q tests/test_mcp_code_analysis.py tests/test_mcp_files.py tests/test_mcp_graph.py \
		tests/test_mcp_connectors.py tests/test_mcp_filters.py tests/test_impact_git.py tests/test_impact_dependency.py tests/test_explorer_call_paths.py

test-mcp-httpx: core
	ARCHKEEL_TEST_HTTPX=1 ARCHKEEL_REQUIRE_PREBUILT=1 $(UV) run --locked --extra mcp python -m pytest -q tests/test_mcp_httpx.py

# The performance measurement (method: docs/architecture/performance.md, numbers: issue #3041):
# the release wheel of one commit through the MCP server on four pinned projects.
# CI does not run it.
.PHONY: bench bench-wheel
BENCH_CACHE ?= $(HOME)/.cache/archkeel-bench
bench:
	@test -n "$(BENCH_COMMIT)$(BENCH_WHEEL)" || { echo "set BENCH_COMMIT=<sha> or BENCH_WHEEL=<path>"; exit 2; }
	$(UV) run --locked --extra mcp python -m tools.bench.run --cache "$(BENCH_CACHE)" \
		$(if $(BENCH_WHEEL),--wheel "$(abspath $(BENCH_WHEEL))",--commit "$(BENCH_COMMIT)") $(if $(BENCH_PUBLISH),--publish,)

bench-wheel:
	@test -n "$(BENCH_COMMIT)" || { echo "set BENCH_COMMIT=<sha>"; exit 2; }
	tools/bench/wheel.sh "$(BENCH_COMMIT)" "$(BENCH_CACHE)"

# The PR gate runs the main-tier tests of the areas that the change selects.
PR_BASE ?= origin/main
# SKIP_STATIC=1: the workflow ran `make ci-pr-static` beside the core build (AD-754).
ifneq ($(strip $(KEEP_GOING)),)
# AD-756: KEEP_GOING=1 runs every step and prints all failures at the end (tools/pr_report.py).
pr-gate: pr-gate-report
else
pr-gate: $(if $(strip $(SKIP_STATIC)),,ci-pr-static) self-check pr-selected-test
endif

# AD-756: the cheap static checks (about 20 s) for an author to run before every push.
pr-precheck:
	$(UV) run --locked python tools/pr_report.py --mode precheck --base "$(PR_BASE)"

# AD-756: every step of the gate, cheap ones first, with one summary of all failures.
pr-gate-report: core
	$(UV) run --locked python tools/pr_report.py --mode report --base "$(PR_BASE)"

# AD-756: Rust format and lint in the PR gate when the change touches src/engine/: `cargo fmt --check` for the
# whole workspace (about 2 s) and `clippy -D warnings` for the touched crates only (tools/native_touched.py).
# PR_HOSTED=1 (the hosted PR gate): the `native` job runs `native-check` (the same fmt, the driver rustfmt and
# the workspace clippy), so this recipe leaves out each of them. A local run keeps all of them.
pr-native-lint:
	@crates="$$($(UV) run --locked python tools/native_touched.py "$(PR_BASE)")"; \
	if [ -z "$$crates" ]; then echo "native lint: src/engine/ is unchanged, nothing to check"; exit 0; fi; \
	status=0; \
	echo "native lint: fmt and clippy for '$$crates'"; \
	if [ -z "$(PR_HOSTED)" ]; then \
		(cd src/engine && cargo fmt --all -- --check) || status=1; \
		(cd src/engine && rustfmt --edition 2021 --check ../../tools/rustc-facts/src/main.rs) || status=1; \
	fi; \
	if [ -z "$(PR_HOSTED)" ] && [ "$$crates" != "-" ]; then \
		(cd src/engine && cargo clippy --locked --all-targets $$crates -- -D warnings) || status=1; \
	fi; exit $$status

pr-selected-test: core
	$(UV) run --locked python tools/rule_catalog.py
	@if [ -n "$(PR_PARALLEL)" ]; then echo "tests run in parallel jobs"; exit 0; fi; \
	parallel=$$($(UV) run --locked python -m tools.select_areas --job "CLI and core" "$(PR_BASE)") || exit $$?; \
	areas=$$($(UV) run --locked python -m tools.select_areas "$(PR_BASE)") || exit $$?; \
	echo "areas: $$areas"; \
	if [ "$$parallel" = run ]; then \
		native=$$($(UV) run --locked python -m tools.select_areas --job native "$(PR_BASE)") || exit $$?; \
		status=0; \
		if [ "$$native" = run ]; then $(MAKE) native-test || status=1; fi; \
		eval "$(FAST_TEST) -m 'not native_wheel and not slow' $$areas" || status=1; \
		exit $$status; \
	else \
		eval "$(FAST_TEST) -m 'not native_wheel and not slow and not debug_build and not heavy' $$areas"; \
	fi

ci-artifacts-clean:
	rm -rf test-artifacts/validation test-artifacts/validation-system

TEST_WORKERS ?= 2

# Pinned Rust tools of the native checks (AD-316, AD-317).
CARGO_DENY_VERSION := 0.20.2
# SHA-256 of the x86_64-unknown-linux-musl release archive of cargo-deny that CI installs.
CARGO_DENY_SHA256 := 9f12ed4c49936e09b48bf862b595cde2fe64fcbd9d74dfacac6131ca824c8d5f
CARGO_AUDITABLE_VERSION := 0.7.7
CARGO_ABOUT_VERSION := 0.9.3

# AD-674: the Python tests of src/engine/ (tools/areas.py) run in the area jobs of the main tier, so native-check
# holds the Rust checks only. The system check runs through self-check: with
# compiler facts (AD-1047) its 9 cold `cargo check` runs do not fit into the 15-minute job of native-check.
# Rust code in src/engine/ (AD-316). Run from src/engine/ so that rust-toolchain.toml selects the toolchain.
native-check:
	$(MAKE) -k native-fmt native-driver-fmt native-clippy native-clippy-min native-clippy-features native-deny native-test

native-fmt:
	cd src/engine && cargo fmt --all --check

native-driver-fmt:
	cd src/engine && rustfmt --edition 2021 --check ../../tools/rustc-facts/src/main.rs

native-clippy:
	cd src/engine && cargo clippy --locked --all-targets -- -D warnings

native-clippy-min:
	cd src/engine && cargo clippy --locked --all-targets --no-default-features -- -D warnings

native-clippy-features:
	cd src/engine && cargo clippy --locked --all-targets --features dump,harness -- -D warnings

native-deny:
	@cargo deny --version 2>/dev/null | grep -qx "cargo-deny $(CARGO_DENY_VERSION)" || \
		{ echo "native-check needs cargo-deny $(CARGO_DENY_VERSION): run make native-tools"; exit 2; }
	cd src/engine && cargo deny --locked check

# AD-1047: the compiler type-reach facts (the contract needs them and the operator allows the build) need the pinned channel with the
# components of tools/rustc-facts/rust-toolchain.toml: `rustc-dev` for the driver and `llvm-tools`, which
# holds the libLLVM that the driver links (without it the link fails). They add about 160 MB, so only the
# jobs that run the self-check of src/engine/ install them; the wheel jobs do not. Each `rustup toolchain
# install` reads the toolchain file of its directory and adds what the channel lacks. The producer runs
# `cargo check --offline` on the whole workspace of src/engine/, with its dev-dependencies. A cold runner has only
# the crates of the core build, so the check fails; `cargo fetch` is the one online step that prevents it.
type-reach-setup:
	cd src/engine && rustup toolchain install
	cd tools/rustc-facts && rustup toolchain install
	cd src/engine && cargo fetch --locked

# Use the embedded source and cache that the built core uses for a scan.
.PHONY: rustc-facts-driver
rustc-facts-driver:
	@src/engine/target/release/archkeel-core prepare-rustc-facts

# AD-1047: the producer tests that run the real toolchain need the pinned channel with `rustc-dev`. They are
# ignored in `cargo test`; run `make type-reach-setup` first. One thread: the tests share one driver build.
# The runner tests produce the facts and write descriptors; the reader tests of the Rust collector read them.
rustc-facts-e2e:
	rm -rf src/engine/target/e2e-facts && mkdir -p src/engine/target/e2e-facts
	cd src/engine && ARCHKEEL_E2E_OUT=$(CURDIR)/src/engine/target/e2e-facts cargo test --locked --no-fail-fast -p archkeel-runner --lib -- --ignored --test-threads=1 --nocapture rustc_facts
	cd src/engine && ARCHKEEL_E2E_OUT=$(CURDIR)/src/engine/target/e2e-facts cargo test --locked --no-fail-fast -p archkeel-rust-collector --lib -- --ignored --test-threads=1 --nocapture type_reach::real_tests

# AD-1047: the driver is outside the workspace, so `native-check` does not lint it. Needs `rustc-dev`.
rustc-facts-clippy:
	cd tools/rustc-facts && RUSTC_BOOTSTRAP=1 cargo clippy --locked -- -D warnings

# The core and the collector tests that run the compiler facts (AD-1047) need `rustc-dev` and
# `ARCHKEEL_ALLOW_BUILD=1`: `native-test-compiler` runs them in their own CI job with its own timeout, so the
# 15-minute budget of `native-check` stays. `native-test` runs the other packages.
native-test: python-resolver-debug
	cd src/engine && cargo test --locked --no-fail-fast --workspace --exclude archkeel-core --exclude archkeel-runner

native-test-compiler: python-resolver-debug
	cd src/engine && ARCHKEEL_ALLOW_BUILD=1 cargo test --locked --no-fail-fast -p archkeel-runner
	cd src/engine && ARCHKEEL_ALLOW_BUILD=1 cargo test --locked --no-fail-fast -p archkeel-core

# AD-754: `make core` builds the core with the fast `gate` profile by default: no LTO, 16 codegen units,
# opt-level 1. The verdicts do not depend on it. Pass ARCHKEEL_CORE_PROFILE=release for the full release
# profile; `make native-wheel` and the nightly run keep the release profile.
ARCHKEEL_CORE_PROFILE ?= gate
CORE_PROFILE_ENV := $(if $(filter gate,$(ARCHKEEL_CORE_PROFILE)),CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_OPT_LEVEL=1,)

# AD-432: the core is the only decision path. `archkeel` finds this release build of the checkout.
# AD-732, AD-736: with ARCHKEEL_CORE_SOURCE=cache (CI restored the core from its cache) and
# ARCHKEEL_NATIVE_TREE (the hash of the native tree) the core is reused only when the stamp next to the
# binary names that tree. The core must also carry the checkout's digest.
# With ARCHKEEL_REQUIRE_PREBUILT set (CI jobs that download the prebuilt core artifact), a missing,
# non-executable, mismatched-stamp, or stale binary fails immediately and never invokes cargo build.
# A cache miss builds, checks and then stamps the binary. Retry once if Cargo reused a stale build.
# A shared machine can bound heavy builds: when ARCHKEEL_HEAVY_LOCK names a command (for example a slot lock),
# `core` and `self-check` each take a slot for their own work. The child sees the lock variable empty.
# A dry run (make -n) takes no slot. Empty by default: CI and users run unchanged.
self-check: core

core self-check:
	@ARCHKEEL_HEAVY_LOCK= $(if $(findstring n,$(firstword -$(MAKEFLAGS))),,$(ARCHKEEL_HEAVY_LOCK)) $(MAKE) --no-print-directory -f $(firstword $(MAKEFILE_LIST)) $@-run

core-run: python-resolver
	@core=src/engine/target/release/archkeel-core$(if $(filter Windows_NT,$(OS)),.exe); \
	stamp=src/engine/target/release/archkeel-core.tree; tree="$$ARCHKEEL_NATIVE_TREE"; \
	build_core() { (cd src/engine && $(CORE_PROFILE_ENV) cargo build --locked --release -p archkeel-core); }; \
	if [ -n "$$ARCHKEEL_REQUIRE_PREBUILT" ]; then \
		if [ ! -x "$$core" ]; then \
			echo "core: prebuilt core is missing or not executable at $$core (ARCHKEEL_REQUIRE_PREBUILT=$$ARCHKEEL_REQUIRE_PREBUILT); refusing to invoke cargo build" >&2; exit 1; \
		fi; \
		if [ -n "$$tree" ] && [ "$$(cat "$$stamp" 2>/dev/null)" != "$$tree" ]; then \
			echo "core: prebuilt core stamp at $$stamp does not match native tree $$tree (ARCHKEEL_REQUIRE_PREBUILT=$$ARCHKEEL_REQUIRE_PREBUILT); refusing to invoke cargo build" >&2; exit 1; \
		fi; \
		if ! "$$core" --check-build-tree src/engine; then \
			echo "core: prebuilt core at $$core failed build-tree check (ARCHKEEL_REQUIRE_PREBUILT=$$ARCHKEEL_REQUIRE_PREBUILT); refusing to invoke cargo build" >&2; exit 1; \
		fi; \
		echo "core: the release core$${tree:+ of tree $$tree} is used (AD-732)"; \
	elif [ "$$ARCHKEEL_CORE_SOURCE" = cache ] && [ -n "$$tree" ] && [ -x "$$core" ] && [ "$$(cat "$$stamp" 2>/dev/null)" = "$$tree" ] && "$$core" --check-build-tree src/engine; then \
		echo "core: the release core of tree $$tree is used (AD-732)"; \
	else \
		rm -f "$$stamp" && build_core || exit $$?; \
		if ! "$$core" --check-build-tree src/engine; then \
			ARCHKEEL_REFRESH_BUILD_TREE=1 build_core && "$$core" --check-build-tree src/engine || exit $$?; \
		fi; \
		[ -z "$$tree" ] || echo "$$tree" > "$$stamp"; \
	fi

.PHONY: python-resolver python-resolver-debug
python-resolver-debug:
ifneq ($(OS),Windows_NT)
	@test -x src/engine/target/debug/pyrefly || python3 src/engine/hatch_build.py src/engine/target/debug
endif

python-resolver:
ifneq ($(OS),Windows_NT)
	@if [ ! -x src/engine/target/release/pyrefly ]; then \
		if [ -n "$$ARCHKEEL_REQUIRE_PREBUILT" ]; then \
			echo "core: the packaged Pyrefly executable is missing from the prebuilt tools" >&2; exit 1; \
		fi; \
		python3 src/engine/hatch_build.py src/engine/target/release; \
	fi
endif

# C1: build the archkeel-runner unit-test binary alongside the gate core so `area-checks`
# runs `measure_scan_input_from_public_corpus_roots` without invoking `cargo test` inside pytest.
runner-tests:
	@out=src/engine/target/release/archkeel-runner-tests$(if $(filter Windows_NT,$(OS)),.exe); \
	if [ -n "$$ARCHKEEL_REQUIRE_PREBUILT" ]; then \
		if [ ! -x "$$out" ]; then \
			echo "runner-tests: prebuilt binary is missing or not executable at $$out (ARCHKEEL_REQUIRE_PREBUILT=$$ARCHKEEL_REQUIRE_PREBUILT); refusing to invoke cargo test" >&2; exit 1; \
		fi; \
		echo "runner-tests: the prebuilt runner test binary is used"; \
	else \
		exe="$$(cd src/engine && $(CORE_PROFILE_ENV) cargo test --locked --release --no-run -p archkeel-runner --lib --message-format=json \
			| python3 -c 'import json, sys; exes = [m["executable"] for line in sys.stdin if (m := json.loads(line)).get("reason") == "compiler-artifact" and m.get("target", {}).get("name") == "archkeel_runner" and "lib" in m.get("target", {}).get("kind", []) and m.get("profile", {}).get("test") and m.get("executable")]; assert len(exes) == 1, exes; print(exes[0])')" || exit $$?; \
		mkdir -p "$$(dirname "$$out")" && cp "$$exe" "$$out" && chmod +x "$$out"; \
	fi

# AD-1130: `src/engine/archkeel.toml` asks for compiler type reach, which runs cargo and the build scripts of the
# scanned workspace. Only the operator allows that, by the environment: this is the one place that does it
# for the self-check.
self-check-run: export ARCHKEEL_ALLOW_BUILD = 1

# ArchKeel as one system: one core run reads the contract tree, collects each part with its own
# `archkeel.toml`, joins the parts and evaluates the whole contract once. The gate (AD-1260) fails
# when the core gave no usable answer, or says FAIL, UNKNOWN or a violation for any rule. A FAIL or
# UNKNOWN exit (1 or 3) of the run does not stop the gate from reporting its result, but never
# passes the target.
SYSTEM_RESULT := test-artifacts/validation-system/result.json
SYSTEM_LOG := test-artifacts/selfcheck/self-validate.log
# AD-1088: read the frame for the summary and keep the gate's exit code.
self-check-run:
	@mkdir -p $(dir $(SYSTEM_RESULT)) $(dir $(SYSTEM_LOG))
	@rm -f $(SYSTEM_RESULT)
	@status=0; \
	$(UV) run --locked python tools/self_check_gate.py --run $(SYSTEM_RESULT) $(if $(NATIVE_SELFCHECK_TIMINGS),--timings "$(NATIVE_SELFCHECK_TIMINGS)") \
		> $(SYSTEM_LOG) 2>&1 || status=$$?; \
	$(UV) run --locked python tools/self_check_summary.py --status $$status --log $(SYSTEM_LOG) --result $(SYSTEM_RESULT); \
	exit $$status

# AD-327: lint warnings only report; a Clippy failure fails the report.
native-report:
	@for lint in indexing_slicing arithmetic_side_effects cast_possible_truncation; do \
		if output=$$(cd src/engine && cargo clippy --locked --message-format short -- -W clippy::$$lint 2>&1); then :; \
		else status=$$?; printf '%s\n' "$$output" >&2; exit $$status; fi; \
		printf '%s: ' $$lint; \
		printf '%s\n' "$$output" | grep -c '^[^ ]*: warning: ' || true; \
	done

# Build the pinned tools from crates.io with their own Cargo.lock; cargo skips an installed tool.
native-tools:
	cargo install --locked cargo-deny@$(CARGO_DENY_VERSION) cargo-auditable@$(CARGO_AUDITABLE_VERSION)

# CI installs the prebuilt Linux x86_64 cargo-deny: it checks the SHA-256 and builds nothing.
cargo-deny-install:
	@set -eu; name=cargo-deny-$(CARGO_DENY_VERSION)-x86_64-unknown-linux-musl; \
		work=$$(mktemp -d); trap 'rm -rf "$$work"' 0; \
		curl -fsSL -o "$$work/$$name.tar.gz" \
			"https://github.com/EmbarkStudios/cargo-deny/releases/download/$(CARGO_DENY_VERSION)/$$name.tar.gz"; \
		echo "$(CARGO_DENY_SHA256)  $$work/$$name.tar.gz" | sha256sum --check --strict; \
		tar -xzf "$$work/$$name.tar.gz" -C "$$work"; \
		mkdir -p "$${CARGO_HOME:-$$HOME/.cargo}/bin"; \
		install -m 0755 "$$work/$$name/cargo-deny" "$${CARGO_HOME:-$$HOME/.cargo}/bin/cargo-deny"

# Cargo consumes `--version` itself even without cargo-auditable, so check PATH and the installed version.
cargo-auditable-install:
	@if ! command -v cargo-auditable >/dev/null 2>&1 || { cargo install --list 2>/dev/null | grep -q '^cargo-auditable v' && ! cargo install --list 2>/dev/null | grep -qx 'cargo-auditable v$(CARGO_AUDITABLE_VERSION):'; }; then \
		cargo install --locked cargo-auditable@$(CARGO_AUDITABLE_VERSION); \
	fi

# Cargo verifies the registry checksum and uses the tool's locked dependencies.
cargo-about-install:
	@cd src/engine && if ! cargo-about --version 2>/dev/null | grep -qx "cargo-about $(CARGO_ABOUT_VERSION)"; then \
		cargo install --locked --features cli cargo-about@$(CARGO_ABOUT_VERSION); \
	fi
	@cargo-about --version | grep -qx "cargo-about $(CARGO_ABOUT_VERSION)" || \
		{ echo "Wheel packaging needs cargo-about $(CARGO_ABOUT_VERSION) on PATH"; exit 2; }

LINT_PATHS := src tests tools/package_plugin.py \
	tools/publish_release.py tools/ci_budget.py tools/ci_daily.py tools/phase_timings.py tools/pr_report.py tools/self_check_gate.py tools/self_check_summary.py tools/file_size.py tools/release_core.py tools/release_system.py tools/release_inputs.py tools/fixture_tree.py tools/fixture_source.py tools/compass_build.py tools/studio_ui.py \
 src/engine/hatch_build.py

lint:
	@status=0; $(UV) run --locked ruff format --check $(LINT_PATHS) || status=1; \
	$(UV) run --locked ruff check $(LINT_PATHS) || status=1; exit $$status

# The build hook imports hatchling, which is a build requirement, not a locked dependency.
HATCHLING_VERSION := 1.33.0

typecheck:
	@status=0; $(UV) run --locked --extra mcp mypy src/archkeel tools/publish_release.py tools/ci_budget.py tools/ci_daily.py tools/phase_timings.py tools/self_check_gate.py tools/self_check_summary.py tools/file_size.py tools/release_core.py tools/release_system.py tools/compass_build.py tools/bench/run.py || status=1; \
	$(UV) run --locked --with hatchling==$(HATCHLING_VERSION) mypy --strict src/engine/hatch_build.py || status=1; exit $$status

flutter-demo-check:
	@command -v "$(FLUTTER_EXECUTABLE)" >/dev/null 2>&1 || test -x "$(FLUTTER_EXECUTABLE)" || { echo "Flutter SDK not found: $(FLUTTER_EXECUTABLE)"; exit 2; }
	@command -v "$(DART_EXECUTABLE)" >/dev/null 2>&1 || test -x "$(DART_EXECUTABLE)" || { echo "Dart SDK not found: $(DART_EXECUTABLE)"; exit 2; }
	"$(FLUTTER_EXECUTABLE)" --version --machine
	"$(DART_EXECUTABLE)" --version
	cd fixtures/I-flutter-shop && "$(FLUTTER_EXECUTABLE)" pub get
	"$(DART_EXECUTABLE)" format --output=none --set-exit-if-changed fixtures/I-flutter-shop/lib fixtures/I-flutter-shop/test
	cd fixtures/I-flutter-shop && "$(FLUTTER_EXECUTABLE)" analyze
	cd fixtures/I-flutter-shop && "$(FLUTTER_EXECUTABLE)" test
	cd fixtures/I-flutter-shop && "$(FLUTTER_EXECUTABLE)" build web --output "$(abspath test-artifacts/flutter-demo/web)"

COMPASS_BUILD_OUT ?= test-artifacts/compass-pinned-build

compass-pinned-build:
	$(UV) run --locked python -m tools.compass_build --flutter "$(FLUTTER_EXECUTABLE)" --out "$(COMPASS_BUILD_OUT)"

# #1313: build an sdist and a platform wheel with the core in `dist/`.
# `make native-wheel` adds the installed-wheel checks.
build: sdist cargo-auditable-install cargo-about-install
	ARCHKEEL_BUNDLE_NATIVE=1 $(UV) build --wheel --no-sources --out-dir dist
	$(UV) tool run --from twine==7.0.0 twine check --strict dist/*

plugin:
	@test -n "$(OUTPUT)" || { echo "OUTPUT is required"; exit 2; }
	$(UV) run --locked python -m tools.package_plugin "$(OUTPUT)"

plugin-release:
	@test -n "$(VERSION)" || { echo "VERSION is required"; exit 2; }
	$(UV) run --locked python -m tools.package_plugin --release-version "$(VERSION)" --expected-version "$(VERSION)" "build/plugin-release/archkeel-plugin-$(VERSION)"
	$(UV) run --locked python -m tools.package_plugin --check --release-version "$(VERSION)" --expected-version "$(VERSION)" "build/plugin-release/archkeel-plugin-$(VERSION).zip"
