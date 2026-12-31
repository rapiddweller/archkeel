// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The standard Maven and Gradle source layout that the Java and Kotlin producers share (#3038).
//!
//! A build file does not name its language, so the tracked sources decide it. A source root is
//! `<module>/src/<set>/java` or `<module>/src/<set>/kotlin`. The syntax inventory owns the test
//! set pattern (`test`, `<target>Test`); every other set is a production set. A Standalone scan reads
//! the production sets only; the collector states each test file that it leaves out. Discovery
//! reads the test sets as test code. Git lists the files, so an ignored build file or source
//! takes no part (#3013).

use super::declared::DeclaredLanguage;
use super::interface::{DetectedProject, DetectionInput};
use super::project_files::{join_rel, ProjectTree, IGNORED_DIRS};
use crate::config_scope::DeclaredScan;
use crate::refusal::Refusal;
use archkeel_facts::request::{JavaSettings, KotlinSettings, SyntaxSettings};
use std::collections::BTreeSet;
use std::path::Path;

/// The files that mark a Maven or Gradle project, in the order that detection tries them.
pub(super) const MANIFESTS: &[&str] = &[
    "pom.xml",
    "build.gradle.kts",
    "build.gradle",
    "settings.gradle.kts",
    "settings.gradle",
];

/// The build files that mark one module of a multi-module build.
const MODULE_FILES: &[&str] = &["pom.xml", "build.gradle.kts", "build.gradle"];
/// Globs covering standard build files and `<module>.gradle(.kts)` files (#3265).
const MODULE_PATTERNS: &[&str] = &["pom.xml", "*.gradle.kts", "*.gradle"];
const SOURCE_DIRS: &[&str] = &["java", "kotlin"];

/// True when `name` is a Maven or Gradle module build file in `dir`, including
/// `<module>.gradle` and `<module>.gradle.kts` (#3265).
pub(super) fn is_module_file(dir: &str, name: &str) -> bool {
    if MODULE_FILES.contains(&name) {
        return true;
    }
    let Some(stem) = name
        .strip_suffix(".gradle.kts")
        .or_else(|| name.strip_suffix(".gradle"))
    else {
        return false;
    };
    let module = dir.rsplit_once('/').map_or(dir, |(_, last)| last);
    // Reject repo root ("" or ".") and `settings.gradle(.kts)` so only module scripts match.
    !module.is_empty() && module != "." && stem == module && stem != "settings"
}

pub(super) fn candidates(root: &str) -> Result<Vec<String>, Refusal> {
    crate::git::project_files(Path::new(root), &source_patterns("")?)
}

fn source_patterns(base: &str) -> Result<[String; 2], Refusal> {
    // Both languages compile in one build. Report files of the other language as excluded.
    let [Some(java), Some(kotlin)] = [JavaSettings::extension(), KotlinSettings::extension()]
    else {
        return Err(Refusal::project(
            "Java and Kotlin each need one source extension".to_owned(),
        ));
    };
    Ok([java, kotlin].map(|suffix| join_rel(base, &format!("**/*.{suffix}"))))
}

/// The project of the language of the syntax settings `S` in `input.base_dir`.
///
/// Discovery admits a language whose source sets hold a file of it, so a module with Java and
/// Kotlin sources gives one scope for each language. Standalone reads the production sets only:
/// a language without a production file takes no part, and production Java and Kotlin together
/// refuse as ambiguous.
pub(super) fn detect<S: SyntaxSettings>(
    fs: &ProjectTree<'_>,
    input: DetectionInput<'_>,
) -> Result<Option<DetectedProject>, Refusal> {
    let language = S::profile().language();
    let extension = S::extension().ok_or_else(|| {
        Refusal::project(format!(
            "{} needs exactly one source extension",
            language.display_name()
        ))
    })?;
    let suffix = format!(".{extension}");
    let base = input.base_dir;
    let under = |name: &str| join_rel(base, &format!("**/{name}"));
    let mut patterns: Vec<String> = MODULE_PATTERNS.iter().map(|name| under(name)).collect();
    patterns.extend(
        SOURCE_DIRS
            .iter()
            .map(|dir| under(&format!("src/*/{dir}/**"))),
    );
    let listed = crate::git::project_files(fs.root().path(), &patterns)?;
    // Discovery probes each manifest directory, so a module is its own project there.
    let modules: BTreeSet<&str> = if input.discovery {
        BTreeSet::from([base])
    } else {
        listed
            .iter()
            .filter_map(|path| module_of(base, path))
            .chain([base])
            .collect()
    };
    let sources: Vec<(String, bool, &str)> = listed
        .iter()
        .filter(|path| path.ends_with(&suffix))
        .filter_map(|path| source_root(&modules, path))
        .filter(|(_, production, _)| input.discovery || *production)
        .collect();
    if sources.is_empty() {
        return Ok(None);
    }
    // The package directory that every file shares becomes the namespace, and each root moves down
    // to it. Without one, the source set folders stay the roots with an empty namespace, as Python
    // import roots do (AD-4469). Module names are package names in both cases. A module of an empty
    // namespace counts an import only when it resolves to a project file (AD-3432).
    let package = shared_package(sources.iter().map(|(_, _, inner)| *inner));
    let roots: Vec<String> = sources
        .iter()
        .map(|(root, _, _)| {
            if package.is_empty() {
                root.clone()
            } else {
                format!("{root}/{package}")
            }
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !input.discovery {
        let tracked = crate::git::project_files(fs.root().path(), &source_patterns(base)?)?;
        // A file in a source set of the other language is that language's production code: its
        // own detection admits it, and both together refuse as an ambiguous layout.
        let claimed = |path: &str| source_root(&modules, path).is_some();
        unread_production(&tracked, &roots, claimed, input.manifest, language.as_str())?;
    }
    Ok(Some(DetectedProject {
        manifest: input.manifest.to_owned(),
        scan: DeclaredScan {
            language: DeclaredLanguage::Default(language),
            roots: roots.clone(),
            namespace: package.replace('/', "."),
        },
        owned_roots: roots,
        unused_declaration: None,
    }))
}

/// Refuse a detected scan that leaves a tracked Java or Kotlin production source unread. ArchKeel
/// chose the roots, so a file outside them could hide a violation behind a PASS. The syntax
/// inventory lists each test source and multi-release source that it leaves out (#3038).
fn unread_production(
    tracked: &[String],
    roots: &[String],
    claimed: impl Fn(&str) -> bool,
    manifest: &str,
    language: &str,
) -> Result<(), Refusal> {
    let unread: Vec<&str> = tracked
        .iter()
        .map(String::as_str)
        .filter(|path| {
            !roots.iter().any(|root| {
                path.strip_prefix(root.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
            })
        })
        .filter(|path| !claimed(path))
        .filter(|path| !archkeel_syntax_inventory::is_test_source(path))
        .filter(|path| !archkeel_syntax_inventory::is_release_source(path, roots))
        .collect();
    if unread.is_empty() {
        return Ok(());
    }
    let shown = unread[..unread.len().min(5)].join(", ");
    let more = if unread.len() > 5 { ", ..." } else { "" };
    Err(Refusal::project(format!(
        "{manifest}: {} tracked .java or .kt files lie outside the detected {} source roots, in no source set, and are no test source: {shown}{more}; declare scan in .archkeel.json or provide archkeel.toml",
        unread.len(),
        language
    )))
}

/// The longest directory that holds every file, as a path under the source roots.
fn shared_package<'a>(files: impl Iterator<Item = &'a str>) -> String {
    let mut shared: Option<Vec<&str>> = None;
    for file in files {
        let dirs: Vec<&str> = file
            .rsplit_once('/')
            .map_or(Vec::new(), |(dir, _)| dir.split('/').collect());
        let common = match &shared {
            None => dirs.len(),
            Some(known) => known.iter().zip(&dirs).take_while(|(a, b)| a == b).count(),
        };
        shared = Some(dirs[..common].to_vec());
    }
    shared.unwrap_or_default().join("/")
}

/// The module directory of a listed build file, outside build output and fixtures.
fn module_of<'a>(base: &str, path: &'a str) -> Option<&'a str> {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let inner = if base.is_empty() {
        dir
    } else {
        dir.strip_prefix(base)?.trim_start_matches('/')
    };
    let skipped = inner
        .split('/')
        .any(|part| IGNORED_DIRS.contains(&part) || part == "fixtures");
    (is_module_file(dir, name) && !skipped).then_some(dir)
}

/// The source root that holds `path`, `<module>/src/<set>/<java|kotlin>`, whether its set is a
/// production set, and the path of the file under it. Only the set position decides, so a module
/// below a `test` directory keeps its production sets.
fn source_root<'a>(modules: &BTreeSet<&str>, path: &'a str) -> Option<(String, bool, &'a str)> {
    modules.iter().find_map(|module| {
        let rest = path.strip_prefix(&join_rel(module, "src/"))?;
        let mut parts = rest.splitn(3, '/');
        let (set, dir, inner) = (parts.next()?, parts.next()?, parts.next()?);
        let set_dir = format!("src/{set}/{dir}");
        let production = !archkeel_syntax_inventory::is_test_source(&set_dir);
        SOURCE_DIRS
            .contains(&dir)
            .then(|| (join_rel(module, &set_dir), production, inner))
    })
}

#[cfg(test)]
#[path = "../../tests/unit/jvm_layout_tests.rs"]
mod tests;
