// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::repository::Root;

/// The probes of one run: the run lists the work tree once (#3013).
fn tree(root: &Root) -> ProjectTree<'_> {
    ProjectTree::new(root, &crate::git::listing(root.path()).unwrap()).unwrap()
}

#[cfg(all(test, unix))]
#[test]
fn discovery_refuses_unreadable_inputs_but_allows_absent_manifests() {
    let dir = crate::repository::tests::scratch("project-detect");
    std::fs::write(dir.join("LICENSE"), "").unwrap();
    crate::tests::commit(&dir);
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut files = tree(&root);
    assert!(files.read_file("Cargo.toml").unwrap().is_none());
    assert!(files.child_names(".").unwrap().is_empty());
    for name in ["tsconfig.json", "pyproject.toml", "setup.py"] {
        std::os::unix::fs::symlink("missing", dir.join(name)).unwrap();
    }
    std::os::unix::fs::symlink("missing", dir.join("Cargo.toml")).unwrap();
    crate::tests::commit(&dir);
    for name in ["tsconfig.json", "pyproject.toml", "setup.py"] {
        assert!(tree(&root).is_file(name).is_err());
    }
    assert!(tree(&root).read_file("Cargo.toml").is_err());
    assert!(tree(&root).child_names(".").is_err());
}

#[test]
fn discovery_only_probes_git_visible_manifests() {
    use std::fs;

    let dir = crate::repository::tests::scratch("manifest-inventory");
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .status()
        .unwrap()
        .success());
    fs::write(dir.join(".gitignore"), "Cargo.toml\npyproject.toml\n").unwrap();
    fs::write(dir.join("Cargo.toml"), "[workspace]").unwrap();
    fs::create_dir_all(dir.join("app/pkg")).unwrap();
    fs::write(dir.join("app/pkg/__init__.py"), "").unwrap();
    fs::write(dir.join("app/setup.py"), "").unwrap();
    fs::write(dir.join("app/pyproject.toml"), "[").unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut cargo = Detection::default();
    let mut failures = Vec::new();
    let projects = discovery_projects(&mut tree(&root), &mut cargo, &mut failures).unwrap();
    assert_eq!(
        projects.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(),
        ["app/setup.py"]
    );
    assert!(failures.is_empty());
    // The ignored Cargo.toml is no input of the run, so the root has no project (#3013).
    assert_eq!(
        detect_single_language(&mut tree(&root), &mut cargo, ".")
            .unwrap_err()
            .to_string(),
        no_project().to_string()
    );

    fs::write(dir.join(".gitignore"), "pyproject.toml\n").unwrap();
    let projects = discovery_projects(&mut tree(&root), &mut cargo, &mut failures).unwrap();
    assert_eq!(
        projects.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(),
        ["Cargo.toml", "app/setup.py"]
    );
    assert!(failures.is_empty());

    fs::write(dir.join(".gitignore"), "").unwrap();
    let projects = discovery_projects(&mut tree(&root), &mut cargo, &mut failures).unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].1, "Cargo.toml");
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].manifest, "app/pyproject.toml");
}

/// The nested ignore file shows the project again. Git cannot read it, gives a warning and lists
/// the project no more.
#[cfg(unix)]
#[test]
fn an_unreadable_ignore_file_refuses_the_project_search() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = crate::repository::tests::scratch("unreadable-ignore");
    fs::write(dir.join(".gitignore"), "gen/*\n!gen/.gitignore\n").unwrap();
    crate::tests::commit(&dir);
    fs::create_dir_all(dir.join("gen/src")).unwrap();
    let nested = dir.join("gen/.gitignore");
    fs::write(&nested, "!Cargo.toml\n!src\n").unwrap();
    fs::write(
        dir.join("gen/Cargo.toml"),
        "[package]\nname='gen'\nversion='0.1.0'\n",
    )
    .unwrap();
    fs::write(dir.join("gen/src/lib.rs"), "").unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let search = || {
        let mut failures = Vec::new();
        discovery_projects(&mut tree(&root), &mut Detection::default(), &mut failures)
    };
    let manifests: Vec<_> = search().unwrap().into_iter().map(|p| p.1).collect();
    assert_eq!(manifests, ["gen/Cargo.toml"]);

    fs::set_permissions(&nested, fs::Permissions::from_mode(0o000)).unwrap();
    // A superuser reads the file, so Git gives no warning.
    if fs::read(&nested).is_ok() {
        return;
    }
    let refusal = search().unwrap_err().to_string();
    fs::set_permissions(&nested, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        refusal.contains("cannot list project files with Git"),
        "{refusal}"
    );
}

#[test]
fn workspace_names_are_local_to_one_discovery() {
    use std::fs;

    let dir = crate::repository::tests::scratch("cargo-discovery");
    fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers=['a','b']\nexclude=['independent','broken']\n",
    )
    .unwrap();
    for member in ["a", "b", "independent"] {
        let folder = dir.join(member);
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::write(folder.join("src/lib.rs"), "").unwrap();
        fs::write(
            folder.join("Cargo.toml"),
            format!("[package]\nname='lib_{member}'\nversion='1.0.0'\n"),
        )
        .unwrap();
    }
    fs::create_dir(dir.join("broken")).unwrap();
    fs::write(dir.join("broken/Cargo.toml"), "[").unwrap();
    crate::tests::commit(&dir);
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let discover = || {
        let mut failures = Vec::new();
        let projects =
            discovery_projects(&mut tree(&root), &mut Detection::default(), &mut failures).unwrap();
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].manifest, "broken/Cargo.toml");
        projects
            .into_iter()
            .map(|(dir, _, scan)| (dir, scan.namespace))
            .collect::<BTreeMap<_, _>>()
    };
    let projects = discover();
    assert_eq!(projects.len(), 4);
    assert_eq!(projects["a"], "lib_a");
    assert_eq!(projects["b"], "lib_b");
    assert_eq!(projects["independent"], "lib_independent");
    fs::write(
        dir.join("b/Cargo.toml"),
        "[package]\nname='new_b'\nversion='1.0.0'\n",
    )
    .unwrap();
    assert_eq!(discover()["b"], "new_b");
}

#[test]
fn standalone_keeps_detector_order_when_one_manifest_is_invalid() {
    let dir = crate::repository::tests::scratch("mixed-detectors");
    std::fs::write(dir.join("Cargo.toml"), "[workspace]").unwrap();
    std::fs::write(dir.join("tsconfig.json"), "{}").unwrap();
    std::fs::write(dir.join("setup.py"), "").unwrap();
    std::fs::create_dir(dir.join("pkg")).unwrap();
    std::fs::write(dir.join("pkg/__init__.py"), "").unwrap();
    std::fs::write(dir.join("pubspec.yaml"), "version: 1.0.0").unwrap();
    crate::tests::commit(&dir);
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut cargo = Detection::default();
    assert!(matches!(
        probe_standalone(&mut tree(&root), &mut cargo, ".").unwrap(),
        StandaloneMatch::Ambiguous(languages) if languages == ["rust", "typescript", "dart", "python"]
    ));
}

#[test]
fn declared_and_explicit_scans_have_the_same_policy() {
    use crate::{ContractFiles, LanguagePrepared};
    let root = crate::repository::tests::scratch("declared-policy");
    std::fs::write(root.join(".archkeel.json"), "{}").unwrap();
    crate::tests::commit(&root);
    let id = crate::tests::identity(root.to_str().unwrap());
    let dirs = ContractFiles::directory(&id, 1 << 26, None).unwrap();
    let repo =
        ContractFiles::prepare_repository(&dirs, &id, (".archkeel.json".into(), vec![])).unwrap();
    let roots = ["src".to_owned()];
    for (name, project) in Profile::ALL
        .iter()
        .map(|p| (p.language_name(), None))
        .chain([("typescript", Some("config/app.json"))])
    {
        let declared = LanguagePrepared::prepare_part(
            &repo,
            "",
            None,
            Some((name, &roots, "app", project)),
            false,
            None,
        )
        .unwrap();
        let mut toml = format!("[scan]\nlanguage = '{name}'\nroots = ['src']\nnamespace = 'app'\n");
        if let Some(path) = project {
            toml.push_str(&format!("tsconfig = '{path}'\n"));
        }
        std::fs::write(root.join("archkeel.toml"), toml).unwrap();
        let explicit = LanguagePrepared::prepare_part(
            &repo,
            "",
            Some(("archkeel.toml", false)),
            None,
            false,
            None,
        )
        .unwrap();
        let bytes = serde_json::to_vec(&declared.policy()).unwrap();
        assert_eq!(
            bytes,
            serde_json::to_vec(&explicit.policy()).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn a_foreign_project_file_is_refused_at_the_declaration() {
    let roots = ["src".to_owned()];
    for &profile in Profile::ALL {
        if profile == Profile::TypeScript {
            continue;
        }
        let scan = (
            profile.language_name(),
            roots.as_slice(),
            "app",
            Some("config/app.json"),
        );
        assert_eq!(
            DeclaredScan::from_tuple(Some(scan)).unwrap_err(),
            crate::config::invalid("scan.tsconfig is only valid when scan.language is typescript")
        );
    }
}

#[test]
fn only_a_missing_or_ambiguous_project_is_no_single_project() {
    use std::fs;

    let dir = crate::repository::tests::scratch("no-single-project");
    fs::create_dir_all(dir.join("a")).unwrap();
    fs::write(dir.join("a/Cargo.toml"), "[package]\nname='a'\n").unwrap();
    crate::tests::commit(&dir);
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let kind = || {
        detect_single_language(&mut tree(&root), &mut Detection::default(), "")
            .unwrap_err()
            .kind
    };
    assert_eq!(kind(), RefusalKind::NoSingleProject);
    // A broken manifest is an error of its project, never "no project".
    fs::write(dir.join("Cargo.toml"), "[").unwrap();
    assert_eq!(kind(), RefusalKind::Project);
    fs::write(dir.join("pyproject.toml"), "[project]\nname='b'\n").unwrap();
    fs::create_dir(dir.join("b")).unwrap();
    fs::write(dir.join("b/__init__.py"), "").unwrap();
    assert_eq!(kind(), RefusalKind::NoSingleProject);
}

/// The scan roots of each Python project, then the stated failures.
fn python_roots(name: &str, files: &[(&str, &str)]) -> Vec<Result<Vec<String>, String>> {
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    python_roots_of(name, &files)
}

fn python_roots_of(name: &str, files: &[(&str, &[u8])]) -> Vec<Result<Vec<String>, String>> {
    let dir = crate::repository::tests::scratch(name);
    for (path, text) in files {
        std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.join(path), text).unwrap();
    }
    crate::tests::commit(&dir);
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut failures = Vec::new();
    let found = discovery_projects(&mut tree(&root), &mut Detection::default(), &mut failures);
    let roots = found
        .unwrap()
        .into_iter()
        .map(|project| Ok(project.2.roots));
    let refused = failures.into_iter().map(|failure| Err(failure.reason));
    roots.chain(refused).collect()
}

const SHOP: [(&str, &str); 3] = [
    ("lib/shop/__init__.py", ""),
    ("examples/__init__.py", ""),
    ("setup.py", "from setuptools import setup\nsetup()\n"),
];

#[test]
fn setuptools_declares_the_folder_of_the_package() {
    let find = "[tool.setuptools.packages.find]\nwhere = [\"lib\"]\n";
    let root = "[tool.setuptools.package-dir]\n\"\" = \"lib\"\n";
    for (file, text) in [
        ("pyproject.toml", find),
        ("pyproject.toml", root),
        (
            "setup.cfg",
            "[metadata]\nname = shop\n[options.packages.find]\nwhere = lib  \n",
        ),
        (
            "setup.cfg",
            "[options]\npackages = find:\npackage_dir =\n    # the root\n    =lib\n",
        ),
        ("setup.cfg", "[options]\r\npackage_dir:\r\n    = lib\r\n"),
        ("setup.cfg", "[options]\npackage_dir = =lib\n"),
    ] {
        let mut files = SHOP.to_vec();
        files.push((file, text));
        let found = python_roots("setuptools-folder", &files);
        assert_eq!(found, [Ok(vec!["lib".to_owned()])], "{text}");
    }
}

#[test]
fn setuptools_can_declare_several_folders() {
    let text = "[tool.setuptools.packages.find]\nwhere = [\"lib\", \"plugins\", \"empty\"]\n";
    let mut files = SHOP.to_vec();
    files.extend([("plugins/tax/__init__.py", ""), ("pyproject.toml", text)]);
    let found = python_roots("setuptools-folders", &files);
    let reason = "package folder declaration not used: \"empty\" has no package";
    assert_eq!(
        found,
        [
            Ok(vec!["lib".to_owned(), "plugins".to_owned()]),
            Err(reason.to_owned())
        ]
    );
}

#[test]
fn other_setuptools_settings_keep_the_old_search() {
    for (file, text) in [
        // `setup.py` is code. The scan does not run it.
        (
            "setup.py",
            "from setuptools import setup\nsetup(package_dir={'': 'lib'})\n",
        ),
        (
            "setup.cfg",
            "[tool:pytest]\nwhere = lib\n[options]\npackages = find:\n",
        ),
        (
            "setup.cfg",
            "[options.packages.find]\nexclude = lib\n#where = lib\n",
        ),
        (
            "pyproject.toml",
            "[tool.setuptools.package-dir]\nshop = \"lib/shop\"\n",
        ),
    ] {
        let mut files = SHOP.to_vec();
        files.push((file, text));
        let found = python_roots("setuptools-other", &files);
        assert_eq!(found, [Ok(vec!["examples".to_owned()])], "{text}");
    }
}

/// A project that opens without the declaration opens with it, and the answer names the reason.
#[test]
fn an_unusable_declaration_keeps_the_old_search_and_is_stated() {
    let find = "[tool.setuptools.packages.find]\nwhere = ";
    let latin = b"[metadata]\nauthor = J\xf6rg\n[options.packages.find]\nwhere = lib\n";
    for (file, text, reason) in [
        (
            "pyproject.toml",
            format!("{find}[\".\"]\n"),
            "\".\" is the project folder",
        ),
        (
            "pyproject.toml",
            format!("{find}[\"missing\"]\n"),
            "\"missing\" has no package",
        ),
        (
            "pyproject.toml",
            format!("{find}[\"docs\"]\n"),
            "\"docs\" has no package",
        ),
        (
            "pyproject.toml",
            format!("{find}[\"../../x\"]\n"),
            "\"../../x\" is not inside the project",
        ),
        (
            "pyproject.toml",
            format!("{find}[\"/lib\"]\n"),
            "\"/lib\" is not inside the project",
        ),
        ("setup.cfg", String::new(), "setup.cfg is not UTF-8"),
    ] {
        let text = if text.is_empty() {
            &latin[..]
        } else {
            text.as_bytes()
        };
        for (package, root) in [
            ("src/shop/__init__.py", "src/shop"),
            ("shop/__init__.py", "shop"),
        ] {
            let files = [
                (file, text),
                (package, b"".as_slice()),
                ("setup.py", b"from setuptools import setup\nsetup()\n"),
                ("docs/conf.py", b""),
                ("b/pyproject.toml", b"[project]\nname = \"good\"\n"),
                ("b/good/__init__.py", b""),
            ];
            let found = python_roots_of("setuptools-unusable", &files);
            let roots: Vec<_> = found.iter().flatten().flatten().collect();
            assert_eq!(roots.len(), 2, "{reason}: {found:?}");
            assert!(root.starts_with(roots[0].as_str()), "{reason}: {found:?}");
            let stated: Vec<_> = found.iter().filter_map(|it| it.as_ref().err()).collect();
            assert!(
                matches!(&stated[..], [it] if it.contains(reason)),
                "{reason}: {found:?}"
            );
        }
    }
}

#[test]
fn a_usable_folder_counts_beside_an_unusable_one() {
    let find = |folders: &str| format!("[tool.setuptools.packages.find]\nwhere = [{folders}]\n");
    for (file, text) in [
        ("pyproject.toml", find("\".\", \"lib\"")),
        ("pyproject.toml", find("\"lib\", \"lib/shop/plugins\"")),
        (
            "pyproject.toml",
            find("\"lib/shop/plugins\", \"./lib/\", \"lib\""),
        ),
        (
            "setup.cfg",
            "[options]\npackage_dir = =lib, x=other/x\n".to_owned(),
        ),
        (
            "setup.cfg",
            "[options]\npackage_dir = x=other/x, = lib\n".to_owned(),
        ),
        // setuptools takes the first folder only.
        (
            "setup.cfg",
            "[options.packages.find]\nwhere =\n    lib\n    other\n".to_owned(),
        ),
        (
            "setup.cfg",
            "[options.packages.find]\nwhere = lib, other\n".to_owned(),
        ),
    ] {
        let mut files = SHOP.to_vec();
        files.extend([
            (file, text.as_str()),
            ("lib/shop/plugins/tax/__init__.py", ""),
            ("other/x/__init__.py", ""),
        ]);
        let found = python_roots("setuptools-usable", &files);
        assert_eq!(found[0], Ok(vec!["lib".to_owned()]), "{text}");
        // The packages beside `lib` stay unread, so the answer names the folder.
        let stated = found.iter().filter_map(|it| it.as_ref().err());
        let stated: Vec<_> = stated.map(|it| it.contains("\".\" is")).collect();
        let expected: &[bool] = if text.contains("\".\"") { &[true] } else { &[] };
        assert_eq!(stated, expected, "{text}: {found:?}");
    }
}
