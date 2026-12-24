// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The standard Maven and Gradle source layout that the Java and Kotlin producers share (#3038).
//!
//! A build file does not name its language, so the tracked sources decide it. A source root is
//! `<module>/src/<set>/java` or `<module>/src/<set>/kotlin` of a production set (`main`, a Kotlin
//! Multiplatform `<target>Main`) or a test set (`test`, `<target>Test`). The collector leaves the
//! test sets out of a production scan and states each file it leaves out. Git lists the files, so
//! an ignored build file or source takes no part (#3013).

use super::declared::DeclaredLanguage;
use super::interface::{DetectedProject, DetectionInput};
use super::project_files::{join_rel, ProjectTree, IGNORED_DIRS};
use crate::config_scope::DeclaredScan;
use crate::refusal::Refusal;
use archkeel_facts::language::Language;
use std::collections::BTreeSet;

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
const SOURCE_DIRS: &[&str] = &["java", "kotlin"];
/// The suffix of the sources of each JVM language.
const SUFFIXES: [(Language, &str); 2] = [(Language::Java, ".java"), (Language::Kotlin, ".kt")];

/// The project of `language` in `input.base_dir`.
///
/// Discovery admits a language whose source sets hold a file of it, so a module with Java and
/// Kotlin sources gives one scope for each language. Standalone admits a language whose
/// production sets hold a file of it: production Java and Kotlin together refuse as ambiguous.
/// The test files of the other language join the roots of a Standalone scan when that language
/// has no production file, so the collector states them instead of leaving them out unseen.
pub(super) fn detect(
    fs: &ProjectTree<'_>,
    input: DetectionInput<'_>,
    language: Language,
) -> Result<Option<DetectedProject>, Refusal> {
    let base = input.base_dir;
    let under = |name: &str| join_rel(base, &format!("**/{name}"));
    let mut patterns: Vec<String> = MODULE_FILES.iter().map(|name| under(name)).collect();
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
    let sources_of = |suffix: &str| -> Vec<(String, bool, &str)> {
        listed
            .iter()
            .filter(|path| path.ends_with(suffix))
            .filter_map(|path| source_root(&modules, path))
            .collect()
    };
    let (own, other): (Vec<_>, Vec<_>) = SUFFIXES
        .iter()
        .map(|(lang, suffix)| (*lang, sources_of(suffix)))
        .partition(|(lang, _)| *lang == language);
    let mut sources = own
        .into_iter()
        .flat_map(|(_, files)| files)
        .collect::<Vec<_>>();
    let produces = |files: &[(String, bool, &str)]| files.iter().any(|(_, main, _)| *main);
    if sources.is_empty() || !(input.discovery || produces(&sources)) {
        return Ok(None);
    }
    if !input.discovery {
        for (_, files) in other {
            if !produces(&files) {
                sources.extend(files);
            }
        }
    }
    // Only Python scans without a namespace, so the package directory that every file shares
    // becomes the namespace, and each root moves down to it: module names stay package names.
    let package = shared_package(sources.iter().map(|(_, _, inner)| *inner));
    if package.is_empty() {
        return Err(Refusal::project(format!(
            "{}: the {} sources share no package directory; declare scan in .archkeel.json or provide archkeel.toml",
            input.manifest,
            language.as_str()
        )));
    }
    let roots: Vec<String> = sources
        .iter()
        .map(|(root, _, _)| format!("{root}/{package}"))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Ok(Some(DetectedProject {
        manifest: input.manifest.to_owned(),
        scan: DeclaredScan {
            language: DeclaredLanguage::Default(language),
            roots: roots.clone(),
            namespace: package.replace('/', "."),
        },
        owned_roots: roots,
    }))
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
    (MODULE_FILES.contains(&name) && !skipped).then_some(dir)
}

/// The source root that holds `path`, `<module>/src/<set>/<java|kotlin>`, whether its set is a
/// production set, and the path of the file under it.
fn source_root<'a>(modules: &BTreeSet<&str>, path: &'a str) -> Option<(String, bool, &'a str)> {
    modules.iter().find_map(|module| {
        let rest = path.strip_prefix(&join_rel(module, "src/"))?;
        let mut parts = rest.splitn(3, '/');
        let (set, dir, inner) = (parts.next()?, parts.next()?, parts.next()?);
        let production = set == "main" || set.ends_with("Main");
        let standard = production || set == "test" || set.ends_with("Test");
        (standard && SOURCE_DIRS.contains(&dir)).then(|| {
            (
                join_rel(module, &format!("src/{set}/{dir}")),
                production,
                inner,
            )
        })
    })
}

#[cfg(test)]
#[path = "../../tests/unit/jvm_layout_tests.rs"]
mod tests;
