// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// One scan of the TypeScript fixtures in the process (AD-406): the derived request, the typed
// reply against the bytes of the binary's producer, and each named refusal.

use std::fs;
use std::io::Read;
use std::path::Path;

use flate2::read::ZlibDecoder;
use serde_json::Value;

use super::*;
use crate::repository::tests::scratch;

/// A project in no Git repository refuses at its Git head, before any listing (#3027).
#[test]
fn a_project_outside_any_repository_refuses_at_its_git_head() {
    let root = scratch("no-repository");
    fs::create_dir_all(root.join("src/shop")).unwrap();
    fs::write(root.join("src/shop/__init__.py"), "").unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = 'python'\nroots = ['src']\nnamespace = 'shop'\n",
    )
    .unwrap();
    let identity = Identity {
        root: root.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let head = git::head(&root).unwrap_err();
    assert_eq!(head.part, "git head");
    let refused = scan(&identity, 1 << 26).err().expect("the scan is refused");
    assert_eq!((refused.part, refused.kind), (head.part, head.kind));
    assert_eq!(refused.reason, head.reason);
    let directories = crate::ContractFiles::directory(&identity, 1 << 26, None).unwrap();
    let listed = directories.listing().unwrap_err();
    assert_eq!((listed.part, listed.reason), (head.part, head.reason));
}

#[cfg(unix)]
#[test]
fn a_git_warning_is_admitted_as_a_source_coverage_gap() {
    use std::os::unix::fs::PermissionsExt;

    let root = scratch("git-coverage");
    fs::create_dir_all(root.join("src/shop")).unwrap();
    fs::write(root.join("src/shop/__init__.py"), "").unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname = 'shop'\nversion = '1'\n",
    )
    .unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = 'python'\nroots = ['src']\nnamespace = 'shop'\n",
    )
    .unwrap();
    commit(&root);
    let ignore = root.join("src/shop/.gitignore");
    fs::write(&ignore, "!extra.py\n").unwrap();
    fs::set_permissions(&ignore, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&ignore).is_ok() {
        return;
    }
    let identity = Identity {
        root: root.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let directories = crate::ContractFiles::directory(&identity, 1 << 26, None).unwrap();
    let scanned = LanguagePrepared::prepare(&identity, &directories, None, None, true)
        .unwrap()
        .collect(None, true);
    fs::set_permissions(&ignore, fs::Permissions::from_mode(0o644)).unwrap();

    let scanned = scanned.unwrap();
    let coverage = &scanned.reply.facts().coverage;
    assert!(!coverage.full_scope);
    assert!(coverage
        .gaps
        .iter()
        .any(|gap| gap.title.contains("src/shop/.gitignore")));
}

#[test]
fn explicit_roots_select_the_configured_profile_and_language() {
    use archkeel_facts::language::Language;
    for (name, profile, language) in [
        ("python", Profile::Python, Language::Python),
        ("dart", Profile::Dart, Language::Dart),
        ("typescript", Profile::TypeScript, Language::TypeScript),
        ("rust", Profile::Rust, Language::Rust),
        ("java", Profile::Java, Language::Java),
        ("kotlin", Profile::Kotlin, Language::Kotlin),
    ] {
        let text = format!("[scan]\nlanguage = '{name}'\nroots = ['src']\nnamespace = 'app'\n");
        let scan = producers::settings::parse(text.as_bytes(), "archkeel.toml", true).unwrap();
        assert_eq!(scan.roots, ["src"]);
        assert_eq!(scan.profile, profile);
        assert_eq!(scan.profile.language(), language);
    }
}

#[test]
fn request_version_and_test_scope_match_the_profile() {
    let source_input = SourceInput {
        root: "/repo".to_owned(),
        git_head: "fixture".to_owned(),
        dirty: Dirty::Known(false),
    };
    for &profile in Profile::ALL {
        for excluded in [false, true] {
            let config = config::Config {
                profile,
                roots: vec!["src".to_owned()],
                namespace: "app".to_owned(),
                contract: Some(".archkeel.json".to_owned()),
                tsconfig: "tsconfig.json".to_owned(),
                bundler: false,
                assembly_manifest: None,
                assembly_page: None,
                exclude_test_sources: excluded,
                python: None,
                import_roots_ambiguous: false,
                typescript_declarations: false,
            };
            let request = serde_json::to_value(request(source_input.clone(), &config)).unwrap();
            assert_eq!(request["resolver"]["language"], profile.language_name());
            if profile == Profile::Python {
                assert_eq!(
                    request["resolver"],
                    serde_json::json!({"language": "python", "phase": "imports"})
                );
            }
            let expected = match (profile, excluded) {
                (Profile::Python, _) => "19.0.0",
                (_, true) => "18.0.0",
                (_, false) => "17.0.0",
            };
            assert_eq!(request["protocol_version"], expected);
            let scope = request["scope"].get("exclude_test_sources");
            if profile == Profile::Python || excluded {
                assert_eq!(scope, Some(&Value::Bool(excluded)));
            } else {
                assert!(scope.is_none());
            }
        }
    }
}

/// The TypeScript fixtures of the repository with a scan configuration.
const FIXTURES: [&str; 3] = ["H-typescript", "F-typescript-story", "L-nest-realworld"];

pub(super) fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A copy of a fixture with a Git directory whose `HEAD` names `HEAD` on `main`.
pub(super) fn repository(fixture: &str) -> crate::repository::tests::Scratch {
    let root = scratch(&format!("fixture-{fixture}"));
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../../../fixtures/{fixture}")),
        &root,
    );
    commit(&root);
    root
}

pub(super) fn commit(root: &Path) {
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ],
    ] {
        assert!(std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .status()
            .unwrap()
            .success());
    }
}

pub(super) fn identity(root: &str) -> Identity<'_> {
    Identity {
        root,
        config: "archkeel.toml",
        discover_root: false,
        git_head: Some(git::head(Path::new(root)).unwrap().leak()),
        dirty: Some(git::dirty(Path::new(root)).unwrap()),
    }
}

pub(super) fn scan(identity: &Identity<'_>, budget: u64) -> Result<Scanned, Refusal> {
    scan_with_options(identity, budget, None, false)
}

fn scan_with_options(
    identity: &Identity<'_>,
    budget: u64,
    clock: Option<&PhaseClock>,
    explorer: bool,
) -> Result<Scanned, Refusal> {
    let directories = crate::ContractFiles::directory(identity, 1 << 26, None)?;
    LanguagePrepared::prepare(identity, &directories, Some(budget), clock, explorer)
        .map_err(|error| match error {
            PrepareError::Input(refusal) | PrepareError::Configuration { refusal, .. } => refusal,
        })?
        .collect(clock, explorer)
}

fn refusal(root: &Path) -> Refusal {
    scan(&identity(root.to_str().unwrap()), 1 << 26)
        .err()
        .expect("the scan is refused")
}

/// The archive omits live built-in names and named type import evidence.
fn assert_only_live_import_evidence_differs(
    live: &[archkeel_facts::Section],
    archived: &[archkeel_facts::Section],
) {
    let mut live = live.to_vec();
    for section in &mut live {
        let archkeel_facts::Section::Imports(records) = section else {
            continue;
        };
        for record in records {
            let import = record.import_mut();
            assert!(import.builtin_names.take().is_some());
            if std::mem::take(&mut import.named_type_import) {
                assert_eq!(import.type_only, Some(true));
                assert!(import.symbol.is_some());
            }
        }
    }
    for section in archived {
        assert!(live.contains(section));
    }
}

/// The byte entry scans the source. It does not ask for the linked page inventory.
pub(super) fn check_typescript_source_facts(
    request: &[u8],
    reply: &archkeel_facts::envelope::Reply,
) {
    let request: Request = serde_json::from_slice(request).unwrap();
    request.validate().unwrap();
    let request = request.typescript().unwrap();
    let mut wire = Vec::new();
    archkeel_typescript_collector::reply(
        &request,
        archkeel_typescript_collector::provenance(),
        archkeel_facts::protocol::reply_version(request.protocol_version),
        &mut wire,
    )
    .unwrap();
    let mut plain = Vec::new();
    ZlibDecoder::new(wire.as_slice())
        .read_to_end(&mut plain)
        .unwrap();
    let archived: archkeel_facts::envelope::Reply = serde_json::from_slice(&plain).unwrap();
    assert!(archived.facts.page_loads.is_none());
    assert!(archived.facts.coverage.scope_states.is_none());
    let facts = &reply.facts;
    assert!(facts.page_loads.is_some());
    assert!(facts.coverage.scope_states.is_some());
    assert_eq!(archived.facts.inputs, facts.inputs);
    assert_eq!(archived.facts.files, facts.files);
    assert_eq!(archived.facts.imports, facts.imports);
    assert_eq!(
        archived.facts.coverage.selected_files,
        facts.coverage.selected_files
    );
    assert_eq!(archived.facts.coverage.gaps, facts.coverage.gaps);
    assert_only_live_import_evidence_differs(&facts.sections, &archived.facts.sections);
}

#[test]
fn each_fixture_scans_in_the_core_and_keeps_the_typed_reply() {
    for fixture in FIXTURES {
        let root = repository(fixture);
        let text = root.to_str().unwrap();
        let scanned = scan(&identity(text), 1 << 26)
            .map_err(|refusal| format!("{fixture}: {refusal}"))
            .unwrap();
        assert_eq!(scanned.profile, Profile::TypeScript);
        assert_eq!(scanned.request.source.root, text);
        assert!(matches!(scanned.request.resolver, Resolver::TypeScript(_)));
        let bytes = serde_json::to_vec(&scanned.request).unwrap();
        check_typescript_source_facts(&bytes, scanned.reply.reply());
        assert!(scanned.reply.facts().profile_limits.is_some());
        assert!(scanned.reply.facts().scope_premise.is_some());
        assert!(!scanned.contract.as_ref().unwrap().1.is_empty());
    }
}

#[test]
fn language_reply_must_name_and_stay_within_the_requested_scope() {
    let root = repository("H-typescript");
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let request = scanned.request;
    let reply = scanned.reply.reply().clone();
    let mut alternate = reply.clone();
    alternate.facts.source.scope = vec!["other/**".to_owned()];
    let error = Prepared::new(request.clone())
        .collect(None, move |_| Ok(alternate), |_| Ok(()))
        .err()
        .expect("another scope must be refused");
    assert!(error.reason.contains("scope"));
    let mut resolution = reply.clone();
    let mut input = resolution.facts.inputs[0].clone();
    input.path = "outside-resolution.json".to_owned();
    input.role = archkeel_facts::envelope::Role::Resolution;
    resolution.facts.inputs.push(input);
    let mut site = resolution.facts.evidence[0].clone();
    site.id = archkeel_facts::ids::EvidenceId::new("EVD-outside-resolution");
    site.file = "outside-resolution.json".to_owned();
    resolution.facts.evidence.push(site);
    Prepared::new(request.clone())
        .collect(None, move |_| Ok(resolution), |_| Ok(()))
        .expect("language resolution evidence outside the roots remains valid");
    let mut outside = reply;
    outside
        .facts
        .coverage
        .selected_files
        .push("other/file.ts".to_owned());
    let error = Prepared::new(request)
        .collect(None, move |_| Ok(outside), |_| Ok(()))
        .err()
        .expect("an outside selected file must be refused");
    assert!(error.reason.contains("scope"));
}

#[test]
fn discovery_collects_when_the_configured_contract_is_missing() {
    use archkeel_facts::envelope::CollectionState;

    let root = repository("H-typescript");
    fs::remove_file(root.join(".archkeel.json")).unwrap();
    let input = identity(root.to_str().unwrap());
    let clock = None;
    let directories = crate::ContractFiles::directory(&input, 1 << 26, None).unwrap();
    assert!(LanguagePrepared::prepare(&input, &directories, Some(1 << 26), clock, true).is_err());
    let scanned = LanguagePrepared::prepare(&input, &directories, None, clock, true)
        .unwrap()
        .collect(clock, true)
        .unwrap();
    assert!(scanned.contract.is_none());
    let facts = scanned.reply.facts();
    assert!(!facts.files.is_empty());
    assert_eq!(
        facts.coverage.scope_states.unwrap().source_calls,
        CollectionState::Unsupported,
    );
}

#[test]
fn a_planted_environment_changes_no_byte_of_the_reply() {
    let root = repository("H-typescript");
    let text = root.to_str().unwrap();
    let request = serde_json::to_vec(&scan(&identity(text), 1 << 26).unwrap().request).unwrap();
    let before = serde_json::to_vec(&reply_of(Profile::TypeScript, &request).unwrap()).unwrap();
    // The planted faults of `plant.rs` read these variables only in a build with `dump`.
    std::env::set_var("ARCHKEEL_PLANT_SKIP", "src/catalog/index.ts:0");
    std::env::set_var("ARCHKEEL_PLANT_SCAN", "import");
    let after = serde_json::to_vec(&reply_of(Profile::TypeScript, &request).unwrap()).unwrap();
    std::env::remove_var("ARCHKEEL_PLANT_SKIP");
    std::env::remove_var("ARCHKEEL_PLANT_SCAN");
    assert_eq!(before, after);
    assert!(test_features().is_empty(), "this test build links dump");
}

#[test]
fn another_head_profile_or_collector_is_refused_by_name() {
    let root = repository("H-typescript");
    let text = root.to_str().unwrap();
    let other = Identity {
        git_head: Some("f".repeat(40).leak()),
        ..identity(text)
    };
    let refusal = scan(&other, 1 << 26)
        .err()
        .expect("another head is refused");
    assert_eq!(refusal.part, "git head");
    let config = root.join("archkeel.toml");
    let original = fs::read_to_string(&config).unwrap();
    fs::write(&config, original.replace("typescript", "python")).unwrap();
    assert_eq!(refusal_part(&root), "config");
    fs::write(&config, format!("{original}collector_argv = [\"/x\"]\n")).unwrap();
    assert_eq!(refusal_part(&root), "collector");
}

fn refusal_part(root: &Path) -> &'static str {
    refusal(root).part
}

#[test]
fn a_configuration_that_points_out_of_the_root_is_refused() {
    let root = repository("H-typescript");
    let config = root.join("archkeel.toml");
    let original = fs::read_to_string(&config).unwrap();
    let outside = root.parent().unwrap().join("outside-tsconfig.json");
    fs::write(&outside, "{}").unwrap();
    let replaced = |from: &str, to: &str| fs::write(&config, original.replace(from, to)).unwrap();
    replaced("\"tsconfig.json\"", "\"../outside-tsconfig.json\"");
    assert!(refusal(&root).reason.contains("safe POSIX relative path"));
    replaced("\"tsconfig.json\"", "\"link.json\"");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, root.join("link.json")).unwrap();
    assert!(refusal(&root)
        .reason
        .contains("TypeScript config is not a file"));
    replaced("roots = [\"src\"]", "roots = [\"up\"]");
    #[cfg(unix)]
    std::os::unix::fs::symlink("..", root.join("up")).unwrap();
    assert!(refusal(&root).reason.contains(
        "cannot inspect up: the link target is outside the Git inventory or the repository"
    ));
    let identity = Identity {
        config: "../archkeel.toml",
        ..identity(root.to_str().unwrap())
    };
    assert_eq!(
        scan(&identity, 1 << 26).err().map(|r| r.part),
        Some("config")
    );
}

#[test]
fn a_build_with_a_test_feature_and_a_panic_of_the_collector_are_refusals() {
    assert_eq!(built(&[]), Ok(()));
    assert_eq!(built(&["dump"]).unwrap_err().part, "build");
    let planted: Option<u8> = std::hint::black_box(None);
    let refusal = run::isolated(move || planted.expect("planted")).unwrap_err();
    assert_eq!(refusal.part, "collector");
    assert_eq!(refusal.kind, RefusalKind::Unsupported);
    assert!(!refusal.reason.contains("planted"));
}

#[test]
#[expect(clippy::panic, reason = "the test checks an unexpected panic payload")]
fn an_unexpected_panic_payload_is_dropped() {
    struct Payload(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Payload {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let payload = Payload(dropped.clone());
    let result: Result<(), _> = run::isolated(move || std::panic::panic_any(payload));
    assert!(result.is_err());
    assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn each_refusal_kind_keeps_its_message() {
    let mut refusal = refused("parse work", "parse_work_limit: src/main.rs");
    assert_eq!(
        refusal.to_string(),
        "collect: unsupported: parse work: parse_work_limit: src/main.rs"
    );
    refusal.kind = RefusalKind::ParseWork;
    assert_eq!(
        refusal.to_string(),
        "collect: parse_work_limit: src/main.rs"
    );
}

#[test]
fn a_contract_over_its_budget_is_refused() {
    let root = repository("H-typescript");
    let refusal = scan(&identity(root.to_str().unwrap()), 10)
        .err()
        .expect("the contract is refused");
    assert_eq!(refusal.part, "contract");
    assert_eq!(
        refusal.to_string(),
        "collect: unsupported: contract: .archkeel.json holds more than 10 bytes"
    );
}

#[test]
fn the_profile_refuses_a_request_for_another_resolver() {
    let root = repository("H-typescript");
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let request = serde_json::to_vec(&scanned.request).unwrap();
    assert!(run::collect(Profile::Rust, &request).is_err());
    let error = reply_of(Profile::Dart, &request).unwrap_err();
    assert!(error.contains("Dart resolver"), "{error}");
    let error = reply_of(Profile::Python, &request).unwrap_err();
    assert!(error.contains("Python resolver"), "{error}");
}

/// AD-688: a reply that names another profile keeps the block of its collector, so admission
/// accepts it; the check of the profile that it names refuses its records, and the trust of the
/// core names the profile (`scan::in_process`).
#[test]
fn a_reply_that_names_the_python_or_the_dart_profile_meets_the_check_of_that_collector() {
    let root = repository(FIXTURES[0]);
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    for (profile, reason) in [
        (
            Profile::Python,
            "the Python target has no standard library table",
        ),
        (Profile::Dart, "a Dart import"),
    ] {
        let mut reply = scanned.reply.reply().clone();
        reply.facts.profile = profile;
        let ingested = archkeel_admission::ingest_typed(reply).unwrap();
        let refused = crate::check(ingested.facts()).err().unwrap_or_default();
        assert!(refused.contains(reason), "{profile:?}: {refused}");
    }
}

#[test]
fn explorer_does_not_change_verification_scope_with_or_without_an_explicit_test_flag() {
    let root = repository("H-typescript");
    let config = root.join("archkeel.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(root.join("src/x.test.ts"), "export const x = 1;\n").unwrap();
    commit(&root);
    for setting in [None, Some(true)] {
        if let Some(excluded) = setting {
            fs::write(
                &config,
                format!("{text}exclude_test_sources = {excluded}\n"),
            )
            .unwrap();
            commit(&root);
        }
        let scans: Vec<_> = [false, true]
            .into_iter()
            .map(|explorer| {
                scan_with_options(&identity(root.to_str().unwrap()), 1 << 26, None, explorer)
                    .unwrap()
            })
            .collect();
        for scanned in &scans {
            assert_eq!(scanned.request.scope.exclude_test_sources, Some(true));
            assert!(!scanned
                .reply
                .facts()
                .coverage
                .selected_files
                .iter()
                .any(|file| file == "src/x.test.ts"));
            assert!(scanned.test_scope_hold().is_none());
        }
        assert_eq!(
            scans[0].reply.facts().coverage.selected_files,
            scans[1].reply.facts().coverage.selected_files
        );
    }
}
