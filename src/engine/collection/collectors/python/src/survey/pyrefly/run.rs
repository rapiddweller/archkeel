// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Stage the collected Python files and run the packaged Pyrefly executable.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Component, Path};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::scip::Index;
use archkeel_facts::pyminor::PyMinor;

use crate::module::Module;
use crate::requirement::Prepared;

const TIMEOUT: Duration = Duration::from_secs(120);

pub(in crate::survey) struct Run {
    workspace: tempfile::TempDir,
    child: Child,
    deadline: Instant,
}

pub(in crate::survey) fn start(prepared: &Prepared, modules: &[Module]) -> Result<Run, String> {
    let exe = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|why| why.to_string())?;
    let directory = exe.parent().ok_or("the core has no parent directory")?;
    let name = if cfg!(windows) {
        "pyrefly.exe"
    } else {
        "pyrefly"
    };
    let binary = directory.join(name);
    #[cfg(test)]
    let binary = test_binary(binary, directory, name);
    if !binary.is_file() {
        return Err("the packaged Pyrefly 1.5.3 executable is missing".to_owned());
    }

    let directory = private_workspace().map_err(|why| why.to_string())?;
    let workspace = directory
        .path()
        .canonicalize()
        .map_err(|why| why.to_string())?;
    let sources = workspace.join("sources");
    fs::create_dir(&sources).map_err(|why| why.to_string())?;
    for module in modules {
        let rel = Path::new(&module.rel);
        if !rel
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err("a Python source path is not inside the request".to_owned());
        }
        let path = sources.join(rel);
        let parent = path.parent().ok_or("a Python source path has no parent")?;
        fs::create_dir_all(parent).map_err(|why| why.to_string())?;
        fs::write(path, module.text()).map_err(|why| why.to_string())?;
    }
    let roots = import_roots(prepared, modules);
    let version = match prepared.interpreter.version.minor() {
        PyMinor::Py311 => "3.11",
        PyMinor::Py312 => "3.12",
        PyMinor::Py313 => "3.13",
        PyMinor::Py314 => "3.14",
    };
    let config = workspace.join("pyrefly.toml");
    let paths: Vec<_> = roots.iter().map(|root| format!("sources/{root}")).collect();
    let paths = serde_json::to_string(&paths).map_err(|why| why.to_string())?;
    let settings = format!(
        "check-unannotated-defs = true\ninfer-return-types = \"checked\"\n\
         python-version = \"{version}\"\npython-platform = \"linux\"\n\
         project-includes = [\"sources/**/*.py\"]\nsearch-path = {paths}\n"
    );
    fs::write(&config, settings).map_err(|why| why.to_string())?;

    let child = Command::new(binary)
        .current_dir(&sources)
        .env_clear()
        .env("HOME", &workspace)
        .env("XDG_CACHE_HOME", &workspace)
        .env("PATH", "")
        .args([
            "check",
            "--skip-interpreter-query",
            "--threads",
            "2",
            "--config",
        ])
        .arg(config)
        .arg("--report-scip")
        .arg(workspace.join("navigation.scip"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|why| format!("cannot start Pyrefly: {why}"))?;

    Ok(Run {
        workspace: directory,
        child,
        deadline: Instant::now() + TIMEOUT,
    })
}

#[cfg(test)]
fn test_binary(binary: std::path::PathBuf, directory: &Path, name: &str) -> std::path::PathBuf {
    let profile = if directory.ends_with("deps") {
        directory.parent()
    } else if directory.ends_with("out") {
        directory.ancestors().nth(4)
    } else {
        None
    };
    profile
        .filter(|_| !binary.is_file())
        .map_or(binary, |path| path.join(name))
}

fn private_workspace() -> std::io::Result<tempfile::TempDir> {
    let builder = tempfile::Builder::new();
    #[cfg(unix)]
    let mut builder = builder;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir()
}

#[cfg(all(test, unix))]
#[test]
fn staged_workspace_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let directory = private_workspace().unwrap();
    let mode = fs::metadata(directory.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

impl Run {
    pub(super) fn finish(mut self) -> Result<Index, String> {
        loop {
            match self
                .child
                .try_wait()
                .map_err(|why| format!("cannot wait for Pyrefly: {why}"))?
            {
                // Pyrefly writes the index even when its type check has diagnostics.
                Some(status) if matches!(status.code(), Some(0 | 1)) => {
                    return Index::read(&self.workspace.path().join("navigation.scip"));
                }
                Some(status) => return Err(format!("Pyrefly stopped ({status})")),
                None if Instant::now() < self.deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                None => return Err("Pyrefly exceeded its 120 second time limit".to_owned()),
            }
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn import_roots<'a>(prepared: &'a Prepared, modules: &'a [Module]) -> Vec<String> {
    let directories_with_init: HashSet<_> = modules
        .iter()
        .filter_map(|module| module.rel.strip_suffix("/__init__.py"))
        .collect();
    let mut roots = BTreeSet::new();
    let mut tests = BTreeSet::new();
    for module in modules {
        let suffix = if module.is_init() {
            "/__init__.py"
        } else {
            ".py"
        };
        let expected = format!("{}{suffix}", module.name.replace('.', "/"));
        if let Some(prefix) = module.rel.strip_suffix(&expected) {
            roots.insert(prefix.strip_suffix('/').unwrap_or("."));
        }
        if let Some(root) = crate::discover::test_root(&module.rel) {
            if !directories_with_init.contains(root) {
                tests.insert(root);
            }
        }
    }
    if roots.is_empty() {
        roots.extend(prepared.request.scope.roots.iter().map(String::as_str));
    }
    roots.extend(tests);
    roots.remove(".");
    let mut ordered: Vec<_> = roots.into_iter().map(str::to_owned).collect();
    ordered.push(".".to_owned());
    ordered
}
