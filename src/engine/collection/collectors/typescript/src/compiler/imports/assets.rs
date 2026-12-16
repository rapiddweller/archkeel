// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind non-code imports to captured files and exact package exports (AD-260).

use serde::{Deserialize, de::IgnoredAny};
use tsrs_core::{ModuleKind, Tristate, tspath};
use tsrs_module::{DefaultResolver, packagejson::JSONData, parse_package_name};
use tsrs_vfs::FS;

use crate::compiler::inputs::{installed, relative};
use crate::compiler::project::Project;

// tsrs keeps the exports but discards the bundler's browser overrides.
#[derive(Deserialize)]
struct Overrides {
    browser: Option<IgnoredAny>,
}

fn no_overrides(project: &Project<'_>, directory: &str) -> bool {
    let path = tspath::combine_paths(directory, &["package.json"]);
    project.inputs.bytes(relative(&path)).is_some_and(|bytes| {
        serde_json::from_slice::<Overrides>(&bytes).is_ok_and(|fields| fields.browser.is_none())
    })
}

pub(super) fn package(
    project: &Project<'_>,
    resolver: &DefaultResolver<'_>,
    source: &str,
    specifier: &str,
) -> Option<String> {
    let options = project.program.options();
    if options.paths.is_some()
        || !options.base_url.is_empty()
        || options.resolve_package_json_exports == Tristate::False
        || specifier.starts_with(['#', '/'])
        || specifier.contains(['\\', '%', '?', '*', ':', '#'])
        || specifier
            .split('/')
            .any(|part| matches!(part, "" | "." | ".." | "node_modules"))
    {
        return None;
    }
    let (name, subpath) = parse_package_name(specifier);
    if subpath.is_empty() {
        return None;
    }
    if let Some(owner) = resolver.get_package_scope_for_path(&tspath::get_directory_path(source)) {
        let package = owner.contents?;
        if !package.parseable
            || package.name.value == name
            || !no_overrides(project, owner.package_directory)
        {
            return None;
        }
    }
    let dir = resolver
        .resolve_package_directory(name, source, ModuleKind::ES_NEXT, None)?
        .resolved_file_name;
    let scope = resolver.get_package_scope_for_path(dir)?;
    let manifest = scope.contents?;
    if !installed(dir)
        || scope.package_directory != dir
        || !manifest.parseable
        || manifest.name.value != name
        || !manifest.exports.is_subpaths()
        || !no_overrides(project, dir)
    {
        return None;
    }
    let key = format!("./{subpath}");
    let export = manifest.exports.as_object().get(&key)?;
    // A redirect can select executable code. Do not treat it as a static asset.
    if !matches!(&export.data, JSONData::String(target) if target == &key) {
        return None;
    }
    let file = format!("{dir}/{subpath}");
    (project.inputs.realpath(&file) == file && project.inputs.bytes(relative(&file)).is_some())
        .then(|| name.to_owned())
}
