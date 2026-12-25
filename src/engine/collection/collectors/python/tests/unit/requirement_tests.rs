// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::request::PythonPhase;
use archkeel_source::test_tree::Tree;
use archkeel_source::ReadScope;

use super::*;

fn state(text: &str) -> (Option<String>, RequirementState) {
    let tree = Tree::new(&[("pyproject.toml", text)]);
    requirement(&mut SourceTree::new(&tree.path()), PYPROJECT)
}

#[test]
fn target_is_selected_inside_the_collector() {
    let tree = Tree::new(&[(
        "pyproject.toml",
        "[project]\nrequires-python = '>=3.13,<3.14'\n",
    )]);
    let mut source_tree = SourceTree::new(&tree.path());
    let mut settings = PythonSettings {
        phase: PythonPhase::Imports,
        code_index: false,
        import_roots_ambiguous: false,
        python: None,
        interpreter: None,
    };
    let (interpreter, source) =
        select_target(&mut source_tree, &settings, PYPROJECT, false).unwrap();
    assert_eq!(interpreter.version.as_str(), "3.13.0");
    assert_eq!(source, TargetSource::Requirement);
    assert!(interpreter
        .stdlib_module_names
        .contains(&"_interpreters".to_owned()));
    settings.python = Some("3.10".to_owned());
    let error = select_target(&mut source_tree, &settings, PYPROJECT, false).unwrap_err();
    assert!(error.contains("3.10") && error.contains("3.11–3.14"));
}

#[test]
fn the_requirement_follows_project_then_poetry() {
    let declared = state("[project]\nrequires-python = \">=3.11\"\n");
    assert_eq!(
        declared,
        (Some(">=3.11".to_owned()), RequirementState::Declared)
    );
    let caret = state("[tool.poetry.dependencies]\npython = \"^3.11\"\n");
    assert_eq!(caret.0.as_deref(), Some(">=3.11,<4.0"));
    assert_eq!(
        state("[tool.poetry]\nname = \"x\"\n").1,
        RequirementState::RequirementMissing
    );
    assert_eq!(
        state("[project]\nrequires-python = 3\n").1,
        RequirementState::RequirementInvalid
    );
    assert_eq!(state("[project\n").1, RequirementState::MetadataInvalid);
    let missing = requirement(
        &mut SourceTree::new(&Tree::new(&[("a.py", "")]).path()),
        PYPROJECT,
    );
    assert_eq!(missing.1, RequirementState::MetadataMissing);
}

#[test]
fn only_a_plain_caret_is_written_out() {
    assert_eq!(normalize_caret(" ^3.11.2 "), ">=3.11.2,<4.0");
    assert_eq!(normalize_caret("^03.1"), "^03.1");
    assert_eq!(normalize_caret("^3.1.2.4"), "^3.1.2.4");
    assert_eq!(normalize_caret(">=3.11"), ">=3.11");
}

/// `tomllib` of CPython 3.11 to 3.14 refuses each of these datetimes.
#[test]
fn a_datetime_that_tomllib_refuses_is_invalid() {
    for text in [
        "d = 1990-12-31T23:59:60Z",
        "d = 1990-12-31T23:59:60",
        "d = 23:59:60",
        "d = 2023-02-29",
        "d = 2024-02-30",
        "d = 2024-04-31",
        "d = 1990-12-31T24:00:00Z",
        "d = 1990-12-31T23:60:00Z",
        "d = 2024-13-01",
        "d = 2024-01-00",
        "d = 0000-01-01",
        "d = 1990-12-31T23:59:59+24:00",
        "d = 1990-12-31T23:59:59+01:60",
        "d = 1990-12-31T23:59Z",
        "d = 23:59",
        "d = 10000-01-01",
        "d = 23:59:59Z",
        "[x]\nd = [{e = 1990-12-31T23:59:60Z}]",
    ] {
        assert_eq!(state(text).1, RequirementState::MetadataInvalid, "{text}");
    }
    for text in [
        "d = 2024-02-29",
        "d = 2000-02-29",
        "d = 1990-12-31T23:59:59+23:59",
        "d = 1990-12-31T23:59:59.999999999Z",
        "d = 23:59:59.1234567",
        "d = 1990-12-31 23:59:59Z",
        "d = 1990-12-31t23:59:59z",
        "d = 1990-12-31T23:59:59-00:00",
    ] {
        assert_eq!(
            state(text).1,
            RequirementState::RequirementMissing,
            "{text}"
        );
    }
}

fn selected(requires: &str) -> Result<String, String> {
    let tree = Tree::new(&[(
        "pyproject.toml",
        &format!("[project]\nrequires-python = '{requires}'\n"),
    )]);
    let settings = PythonSettings {
        phase: PythonPhase::Imports,
        code_index: false,
        import_roots_ambiguous: false,
        python: None,
        interpreter: None,
    };
    select_target(
        &mut SourceTree::new(&tree.path()),
        &settings,
        PYPROJECT,
        false,
    )
    .map(|(found, _)| found.version.as_str().to_owned())
}

#[test]
fn poetry_declared_unsupported_version_is_refused_unless_overridden() {
    let tree = Tree::new(&[(
        "pyproject.toml",
        "[tool.poetry.dependencies]\npython = '^3.9'\n",
    )]);
    let mut source_tree = SourceTree::new(&tree.path());
    let mut settings = PythonSettings {
        phase: PythonPhase::Imports,
        code_index: false,
        import_roots_ambiguous: false,
        python: None,
        interpreter: None,
    };
    assert!(select_target(&mut source_tree, &settings, PYPROJECT, false)
        .unwrap_err()
        .contains("3.9"));
    settings.python = Some("3.11".to_owned());
    assert_eq!(
        select_target(&mut source_tree, &settings, PYPROJECT, false)
            .unwrap()
            .0
            .version
            .as_str(),
        "3.11.0"
    );
}

#[test]
fn a_range_selects_the_lowest_declared_version() {
    for range in [">=3.10", ">=3.9,<4", ">=3.10,<3.13"] {
        let error = selected(range).unwrap_err();
        assert!(error.contains("unsupported"));
        assert!(
            error.contains(&format!("{range} allows 3.11")) && error.contains("archkeel.toml"),
            "{error}"
        );
    }
    assert_eq!(selected(">=3.11").unwrap(), "3.11.0");
    assert_eq!(selected(">=3.12").unwrap(), "3.12.0");
}

#[test]
fn a_range_entirely_below_the_supported_versions_keeps_the_refusal() {
    for range in [">=3.9,<3.11", ">=3.8,<3.10", ">=3.10,<3.11"] {
        let error = selected(range).unwrap_err();
        assert!(
            error.contains("unsupported")
                && error.contains("3.11–3.14")
                && !error.contains("allows 3.11"),
            "{range}: {error}"
        );
    }
}

#[test]
fn annotations_are_lazy_when_the_requirement_allows_python_3_14() {
    let lazy = |pyproject: Option<&str>, python: Option<&str>, minor: u8| {
        let files: Vec<(&str, &str)> = pyproject
            .map(|text| ("pyproject.toml", text))
            .into_iter()
            .collect();
        let tree = Tree::new(&files);
        let settings = PythonSettings {
            phase: PythonPhase::Imports,
            code_index: false,
            import_roots_ambiguous: false,
            interpreter: None,
            python: python.map(ToOwned::to_owned),
        };
        lazy_annotations(
            &mut SourceTree::new(&tree.path()),
            &settings,
            minor,
            PYPROJECT,
        )
    };
    let project = |range: &str| format!("[project]\nrequires-python = \"{range}\"\n");
    // #1523: a range without an upper bound, or one that ends above 3.14, allows 3.14.
    assert!(lazy(Some(&project(">=3.11")), None, 11));
    assert!(lazy(Some(&project(">=3.11,<4")), None, 11));
    assert!(lazy(Some(&project(">=3.11,<3.14.1")), None, 11));
    assert!(lazy(Some(&project("~=3.11")), None, 11));
    assert!(lazy(None, None, 14));
    assert!(!lazy(Some(&project(">=3.11,<3.14")), None, 11));
    assert!(!lazy(Some(&project(">=3.11,<3.13")), Some("3.12"), 12));
    // Without a range, a `python` setting below 3.14 is the statement of the project.
    assert!(!lazy(None, Some("3.12"), 12));
}

fn scripts_of(text: &str) -> Result<Vec<Script>, String> {
    let tree = Tree::new(&[("pyproject.toml", text)]);
    scripts(&tree.path(), PYPROJECT, tree.scope())
}

#[test]
fn the_scripts_come_from_both_script_tables() {
    let found = scripts_of(
        "[project.scripts]\ntool = \"pkg.cli:main\"\n[project.gui-scripts]\nwin = \"pkg.gui:run\"\n",
    )
    .unwrap();
    assert_eq!(
        found,
        [
            Script {
                table: ScriptTable::Console,
                name: "tool".to_owned(),
                target: "pkg.cli:main".to_owned()
            },
            Script {
                table: ScriptTable::Gui,
                name: "win".to_owned(),
                target: "pkg.gui:run".to_owned()
            },
        ]
    );
}

#[test]
fn no_script_table_and_no_file_declare_no_script() {
    assert_eq!(scripts_of("[project]\nname = \"x\"\n"), Ok(Vec::new()));
    let tree = Tree::new(&[("a.py", "")]);
    assert_eq!(
        scripts(&tree.path(), PYPROJECT, tree.scope()),
        Ok(Vec::new())
    );
}

#[test]
fn a_file_or_a_value_that_cannot_be_read_is_an_error_not_an_empty_list() {
    assert!(scripts_of("[project\n").is_err());
    assert!(scripts_of("[project.scripts]\ntool = 3\n").is_err());
    assert!(scripts_of("[project]\nscripts = \"x\"\n").is_err());
}

// #3013: a manifest outside the read scope declares no script, also when it exists on disk.
#[test]
fn a_manifest_outside_the_read_scope_declares_no_script() {
    let tree = Tree::new(&[(
        "pyproject.toml",
        "[project.scripts]\ntool = \"pkg.cli:main\"\n",
    )]);
    let scope = ReadScope::Inventory(std::sync::Arc::default());
    assert_eq!(scripts(&tree.path(), PYPROJECT, scope), Ok(Vec::new()));
}

// #3013: an ignored `pyproject.toml` link is no input of the run, so its metadata is missing,
// not invalid. The whole tree still sees the link.
#[cfg(unix)]
#[test]
fn an_ignored_manifest_link_is_missing_metadata_not_invalid() {
    let tree = Tree::new(&[("src/a.py", "")]);
    std::os::unix::fs::symlink("missing.toml", tree.root.join(PYPROJECT)).unwrap();
    let state = |mut source: SourceTree| requirement(&mut source, PYPROJECT).1;
    assert_eq!(
        state(SourceTree::scoped(&tree.path(), tree.scope())),
        RequirementState::MetadataMissing
    );
    assert_eq!(
        state(SourceTree::new(&tree.path())),
        RequirementState::MetadataInvalid
    );
}
