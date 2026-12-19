// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::ffi::OsStr;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::repository::tests::scratch;

#[cfg(unix)]
#[test]
fn failing_cargo_reports_cargo_version_and_first_stderr_line() {
    let dir = scratch("old-cargo-stub");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("cargo");
    fs::write(
        &stub,
        r#"#!/bin/sh
if [ "$1" = "--version" ]; then
    echo "cargo 1.70.0 (test-stub)"
    exit 0
fi
echo "error: failed to parse manifest at /tmp/x/Cargo.toml: feature edition2024 is required" >&2
echo "second stderr line" >&2
exit 101
"#,
    )
    .unwrap();
    let mut perms = fs::metadata(&stub).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&stub, perms).unwrap();

    let repo = scratch("old-cargo-repo");
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    let manifest = repo.join("Cargo.toml").canonicalize().unwrap();
    let error = query_manifest_with(stub.as_os_str(), &manifest, Some(&repo))
        .err()
        .expect("old cargo stub must fail");
    assert!(
        error.cause.contains("cargo 1.70.0 (test-stub)"),
        "expected cargo version in cause: {}",
        error.cause
    );
    assert!(
        error.cause.contains(
            "error: failed to parse manifest at /tmp/x/Cargo.toml: feature edition2024 is required"
        ),
        "expected first stderr line in cause: {}",
        error.cause
    );
    assert!(!error.cause.contains("second stderr line"));
    assert!(!error.next_action.is_empty());
}

#[cfg(unix)]
#[test]
fn failed_version_keeps_workspace_without_claiming_a_version() -> Result<(), &'static str> {
    let repo = scratch("cargo-version-failure");
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let bin = repo.join("cargo-stub");
    let metadata = serde_json::json!({
        "workspace_root": repo.to_string_lossy(),
        "workspace_members": ["demo"],
        "packages": [{"id": "demo", "name": "demo", "manifest_path": repo.join("Cargo.toml")}],
    });
    fs::write(&bin, format!("#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then exit 23; fi\ncat <<'JSON'\n{metadata}\nJSON\n")).unwrap();
    let mut perms = fs::metadata(&bin).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&bin, perms).unwrap();
    let root = Root::of(repo.to_str().unwrap()).unwrap();
    let mut cargo = CargoMetadata {
        override_cmd: Some((bin, vec![])),
        ..Default::default()
    };
    let CargoMetadataState::Available(snapshot) =
        cargo.snapshot_for_roots(&root, &[".".to_owned()], &[])
    else {
        return Err("successful metadata must remain available");
    };
    assert_eq!(snapshot.cargo_version, None);
    assert_eq!(snapshot.workspaces.len(), 1);
    assert_eq!(snapshot.workspaces[0].packages[0].name, "demo");
    Ok(())
}

#[test]
fn missing_cargo_reports_named_cause_and_next_action() {
    let repo = scratch("missing-cargo-repo");
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let manifest = repo.join("Cargo.toml").canonicalize().unwrap();
    let error = query_manifest_with(
        OsStr::new("/nonexistent-archkeel-cargo-binary"),
        &manifest,
        Some(&repo),
    )
    .err()
    .expect("missing cargo must fail");
    assert!(error.cause.contains("not found"));
    assert!(error.next_action.contains("Install"));
}

#[test]
fn query_manifest_runs_in_process_private_empty_dir() {
    let temp = private_temp_dir().unwrap();
    assert!(temp.path().is_dir());
    assert_ne!(temp.path(), std::env::temp_dir());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn valid_json_missing_required_keys_is_unavailable() {
    let dir = scratch("empty-json-cargo-stub");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("cargo");
    fs::write(&stub, "#!/bin/sh\necho '{}'\n").unwrap();
    let mut perms = fs::metadata(&stub).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&stub, perms).unwrap();

    let repo = scratch("empty-json-cargo-repo");
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let manifest = repo.join("Cargo.toml").canonicalize().unwrap();
    let error = query_manifest_with(stub.as_os_str(), &manifest, Some(&repo))
        .err()
        .expect("empty JSON object must fail");
    assert!(
        error.cause.contains("incomplete JSON") && error.cause.contains("workspace_root"),
        "unexpected cause: {}",
        error.cause
    );
}

#[test]
fn malformed_manifest_reports_cargo_version_and_stderr() {
    let repo = scratch("malformed-cargo-manifest");
    fs::write(repo.join("Cargo.toml"), "[package\n").unwrap();
    let root = Root::of(repo.to_str().unwrap()).unwrap();
    let mut cargo = CargoMetadata::new();
    let state = cargo.snapshot_for_roots(&root, &[".".to_owned()], &[]);
    assert!(
        matches!(state, CargoMetadataState::Unavailable { .. }),
        "expected Unavailable for malformed manifest, got {state:?}"
    );
    if let CargoMetadataState::Unavailable { cause, next_action } = state {
        assert!(
            cause.contains("cargo "),
            "expected cargo version in cause: {cause}"
        );
        assert!(
            cause.contains("failed"),
            "expected failure text in cause: {cause}"
        );
        assert!(!next_action.is_empty());
    }
}

#[test]
fn format_cargo_stderr_keeps_first_line_and_caused_by_lines() {
    let stderr = "\
error: failed to parse manifest at `/repo/crates/app/Cargo.toml`

Caused by:
  error inheriting `base-crate` from workspace root manifest's `workspace.dependencies.base-crate`

Caused by:
  `workspace.dependencies` was not defined
";
    let formatted = format_cargo_stderr(stderr);
    assert!(formatted.starts_with("error: failed to parse manifest"));
    assert!(formatted.contains("base-crate"), "{formatted}");
    assert!(
        formatted.contains("`workspace.dependencies` was not defined"),
        "{formatted}"
    );
    assert_eq!(format_cargo_stderr("  \n\t\n"), "no error output");
}

#[test]
fn nearest_manifest_stops_at_repository_and_finds_nested_manifest() {
    let root = scratch("nearest-manifest");
    let nested = root.join("member/src");
    fs::create_dir_all(&nested).unwrap();
    fs::write(root.join("Cargo.toml"), "").unwrap();
    assert_eq!(
        nearest_manifest(&root, &nested),
        Some(root.join("Cargo.toml"))
    );
    fs::write(root.join("member/Cargo.toml"), "").unwrap();
    assert_eq!(
        nearest_manifest(&root, &nested),
        Some(root.join("member/Cargo.toml"))
    );
    fs::remove_file(root.join("member/Cargo.toml")).unwrap();
    fs::remove_file(root.join("Cargo.toml")).unwrap();
    assert_eq!(nearest_manifest(&root, &nested), None);
}

#[test]
fn ignored_manifest_cannot_disable_a_project_but_an_admitted_error_must() -> Result<(), &'static str>
{
    let repo = scratch("cargo-inventory");
    fs::write(repo.join("Cargo.toml"), "[workspace]\n").unwrap();
    fs::write(repo.join(".gitignore"), "scratch/\n").unwrap();
    crate::tests::commit(&repo);
    fs::create_dir(repo.join("scratch")).unwrap();
    fs::write(repo.join("scratch/Cargo.toml"), "[package\n").unwrap();
    let root = Root::of(repo.to_str().unwrap()).unwrap();
    let roots = [".".to_owned()];
    let mut cargo = CargoMetadata::new();
    let CargoMetadataState::Available(snapshot) = cargo.snapshot_for_roots(&root, &roots, &[])
    else {
        return Err("ignored manifest disabled the project");
    };
    assert_eq!(snapshot.workspaces.len(), 1);
    assert_eq!(cargo.answers.len(), 1);

    fs::write(repo.join(".gitignore"), "").unwrap();
    let excluded = ["scratch".to_owned()];
    assert_eq!(
        CargoMetadata::new().snapshot_for_roots(&root, &roots, &excluded),
        CargoMetadataState::Available(snapshot)
    );
    let CargoMetadataState::Available(partial) =
        CargoMetadata::new().snapshot_for_roots(&root, &roots, &[])
    else {
        return Err("a rejected manifest erased a valid workspace");
    };
    assert_eq!(partial.workspaces.len(), 1);
    assert!(partial.unread_configs.iter().any(|problem| {
        problem.file == "scratch/Cargo.toml" && problem.reason.contains("cargo metadata")
    }));
    assert!(partial.overrides.all.is_some());
    Ok(())
}

#[test]
fn scan_root_with_manifest_also_discovers_nested_workspaces() -> Result<(), &'static str> {
    let repo = scratch("nested-cargo-workspaces");
    fs::write(
        repo.join("Cargo.toml"),
        "[workspace]\nmembers = ['member']\nexclude = ['independent']\n",
    )
    .unwrap();
    for name in ["member", "independent"] {
        let dir = repo.join(name);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/lib.rs"), "").unwrap();
        let workspace = if name == "independent" {
            "[workspace]"
        } else {
            ""
        };
        fs::write(
            dir.join("Cargo.toml"),
            format!("[package]\nname='{name}'\nversion='0.1.0'\n{workspace}\n"),
        )
        .unwrap();
    }
    crate::tests::commit(&repo);
    let root = Root::of(repo.to_str().unwrap()).unwrap();
    let mut cargo = CargoMetadata::new();
    let CargoMetadataState::Available(snapshot) =
        cargo.snapshot_for_roots(&root, &[".".to_owned()], &[])
    else {
        return Err("both workspaces must be available");
    };
    assert_eq!(snapshot.workspaces.len(), 2);
    let names: BTreeSet<_> = snapshot
        .workspaces
        .iter()
        .flat_map(|workspace| &workspace.packages)
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, BTreeSet::from(["independent", "member"]));
    assert_eq!(cargo.answers.len(), 2, "do not query a known member again");
    Ok(())
}
