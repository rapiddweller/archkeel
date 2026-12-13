// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve exact browser URLs and measure each script in its own compiler context.

mod assembly;

use crate::{Gap, Project, ROOT, Result, Scope, imports, runtime};
use archkeel_snapshot::paths::{dirname, is_outside, join, within};
use runtime::{Effect, Operation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;
use tsrs_compiler::{ProgramOptions, new_compiler_host, new_program};
use tsrs_core::{CompilerOptions, ModuleDetectionKind, P, Tristate};
use tsrs_tsoptions::new_parsed_command_line;
use tsrs_vfs::vfstest;

#[derive(Deserialize)]
pub(crate) struct PageInput {
    path: String,
    digest: Option<String>,
    state: State,
    assembly: Option<assembly::ManifestInput>,
}

#[derive(Deserialize)]
pub(crate) struct AssemblyRequest {
    page: String,
    manifest: String,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum State {
    Observed {
        loads: Vec<Script>,
        gaps: Vec<i64>,
        base_uncertain: bool,
        import_map: bool,
        admission_incomplete: bool,
        other_code: bool,
    },
    Svg {
        other_code: bool,
    },
    Unreadable,
    Undecodable,
}

#[derive(Deserialize)]
struct Script {
    offset: usize,
    line: i64,
    module: bool,
    #[serde(flatten)]
    code: Code,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Code {
    Url {
        url: String,
    },
    Inline {
        body: Range<usize>,
        prefix_lines: usize,
    },
}

#[derive(Serialize)]
pub(crate) struct Pages {
    loads: Vec<Load>,
    assembly: Option<assembly::Assembly>,
}

#[derive(Serialize)]
struct Load {
    page: String,
    source: String,
    line: i64,
    url: Option<String>,
    target: Arc<Target>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Target {
    File {
        path: String,
        identity: String,
        writes: Vec<Write>,
    },
    Inline {
        writes: Vec<Write>,
    },
    Unresolved {
        reason: &'static str,
    },
}

#[derive(Serialize)]
struct Write {
    position: [usize; 3],
    line: i64,
    operation: Option<Operation>,
}

fn writes(effects: Vec<Effect>, offset: usize, line: i64, file: &str) -> Result<Vec<Write>> {
    effects
        .into_iter()
        .map(|e| {
            let mut op = e.operation;
            op.place.file = file.to_owned();
            Ok(Write {
                position: [offset, usize::try_from(op.start)?, usize::try_from(op.end)?],
                line: op.place.line + line,
                operation: e.exact.then_some(op),
            })
        })
        .collect()
}

struct ScriptFacts {
    effects: Vec<Effect>,
    routes: Vec<(i64, Option<String>)>,
}

fn inspect(
    project: &Project<'_>,
    code: &str,
    module: bool,
    ranges: Option<&[Range<u32>]>,
) -> Result<Option<ScriptFacts>> {
    let name = "/work/script.js";
    let fs = vfstest::from_map([(name, code.as_bytes().to_vec())], true);
    let options = CompilerOptions {
        allow_js: Tristate::True,
        no_lib: Tristate::True,
        no_resolve: Tristate::True,
        module_detection: ModuleDetectionKind::Legacy,
        types: Some(Vec::new()),
        ..Default::default()
    };
    let config = new_parsed_command_line(
        P::new(options),
        vec![name.to_owned()],
        Vec::new(),
        Default::default(),
    );
    let host = new_compiler_host(ROOT, Arc::new(fs), "", None, None, None);
    let mut opts = ProgramOptions::new(P::new(config), host);
    opts.single_threaded = Tristate::True;
    opts.skip_module_resolution = true;
    let program = new_program(project.context, opts).map_err(|e| e.to_string())?;
    let source = program
        .get_source_file(name)
        .ok_or("missing script source")?;
    crate::project::depth(
        source,
        archkeel_snapshot::work::depth_limit().ok_or("missing script budget")?,
    )?;
    let mut checker = program.get_type_checker_for_file_exclusive(project.context, source);
    let observed = runtime::collect_page(&mut checker, source, module, ranges)?;
    if !observed.valid {
        return Ok(None);
    }
    Ok(Some(ScriptFacts {
        effects: observed.effects,
        routes: if ranges.is_none() {
            imports::routes(source)?
        } else {
            Vec::new()
        },
    }))
}

struct Route {
    source: String,
    line: i64,
    url: Option<String>,
    module: bool,
    via_import: bool,
}

impl Route {
    fn path(&self) -> Option<String> {
        let url = self.url.as_deref()?;
        if url.split('/').any(str::is_empty)
            || url
                .bytes()
                .any(|b| !(0x21..=0x7e).contains(&b) || b":\\%?#&".contains(&b))
        {
            return None;
        }
        if self.via_import && !url.starts_with("./") && !url.starts_with("../") {
            return None;
        }
        let name = join(dirname(&self.source), url);
        (!is_outside(&name)).then_some(name)
    }
}

fn follow(queue: &mut Vec<Route>, source: &str, offset: i64, routes: &[(i64, Option<String>)]) {
    queue.extend(routes.iter().map(|(line, url)| Route {
        source: source.to_owned(),
        line: line + offset,
        url: url.clone(),
        module: true,
        via_import: true,
    }));
}

struct Observed {
    target: Arc<Target>,
    routes: Vec<(i64, Option<String>)>,
}

fn unresolved(reason: &'static str) -> Arc<Target> {
    Arc::new(Target::Unresolved { reason })
}

fn external(project: &Project<'_>, scope: &Scope, name: &str, module: bool) -> Result<Observed> {
    let Some(code) = project.page_text(name) else {
        return Ok(Observed {
            target: unresolved("cannot resolve the script or scan root identity"),
            routes: vec![],
        });
    };
    let Some(facts) = inspect(project, &code, module, None)? else {
        return Ok(Observed {
            target: unresolved("cannot parse the script at its static URL"),
            routes: vec![],
        });
    };
    let identity = project.identity(name);
    let writes = if scope.roots.iter().any(|root| within(root, &identity)) {
        vec![]
    } else {
        writes(facts.effects, 0, 0, name)?
    };
    Ok(Observed {
        target: Arc::new(Target::File {
            path: name.to_owned(),
            identity: identity.to_owned(),
            writes,
        }),
        routes: facts.routes,
    })
}

fn page_scripts(
    project: &Project<'_>,
    input: &PageInput,
    content: &str,
    loads: &mut Vec<Load>,
) -> Result<Vec<Route>> {
    let page = &input.path;
    let mut queue = Vec::new();
    let mut push = |line, target| {
        loads.push(Load {
            page: page.clone(),
            source: page.clone(),
            line,
            url: None,
            target,
        })
    };
    let State::Observed {
        loads: scripts,
        gaps,
        other_code,
        ..
    } = &input.state
    else {
        return Err("missing page context".into());
    };
    for &line in gaps {
        push(line, unresolved("uncertain HTML script context"))
    }
    for script in scripts {
        let line = script.line;
        match &script.code {
            Code::Url { url } => queue.push(Route {
                source: page.clone(),
                line,
                url: Some(url.clone()),
                module: script.module,
                via_import: false,
            }),
            Code::Inline { body, prefix_lines } => {
                if *prefix_lines > body.start {
                    return Err("invalid inline prefix".into());
                }
                let code = "\n".repeat(*prefix_lines)
                    + content.get(body.clone()).ok_or("invalid script range")?;
                let Some(facts) = inspect(project, &code, script.module, None)? else {
                    push(line, unresolved("cannot parse the inline script"));
                    continue;
                };
                follow(&mut queue, page, line - 1, &facts.routes);
                push(
                    line,
                    Arc::new(Target::Inline {
                        writes: writes(facts.effects, script.offset, line - 1, page)?,
                    }),
                );
            }
        }
    }
    if *other_code {
        push(
            1,
            unresolved("the HTML page can run code outside script elements"),
        )
    }
    Ok(queue)
}

pub(crate) fn collect(project: &Project<'_>, scope: &Scope, gaps: &mut Vec<Gap>) -> Result<Pages> {
    let mut loads = Vec::new();
    let mut loaded = BTreeSet::new();
    let mut cache = BTreeMap::new();
    let mut pages = BTreeMap::new();
    if scope.page_inputs.is_empty() && scope.assembly.is_none() {
        return Ok(Pages {
            loads,
            assembly: None,
        });
    }
    for input in &scope.page_inputs {
        let page = &input.path;
        let mut reject = |reason| {
            loads.push(Load {
                page: page.clone(),
                source: page.clone(),
                line: 1,
                url: None,
                target: unresolved(reason),
            })
        };
        let bytes = project.inputs.bytes(page);
        if input.digest.is_none() || input.digest != project.inputs.digest(page) {
            reject("cannot read the verified HTML page");
            continue;
        }
        let (base, map) = match input.state {
            State::Unreadable => {
                reject("cannot read the verified HTML page");
                continue;
            }
            State::Undecodable => {
                reject("cannot decode the HTML page as UTF-8");
                continue;
            }
            State::Svg { other_code } => {
                if other_code {
                    gaps.push(Gap::collection(format!("Source file under the scan roots is a code form that the collector does not read: {page}: scripts of SVG images"),None))
                }
                continue;
            }
            State::Observed {
                base_uncertain,
                import_map,
                ..
            } => (base_uncertain, import_map),
        };
        let content = String::from_utf8(bytes.ok_or("unmeasured page")?)?;
        pages.insert(page.as_str(), input);
        let mut queue = page_scripts(project, input, &content, &mut loads)?;
        let mut visited = BTreeSet::new();
        while let Some(route) = queue.pop() {
            let path = route.path().filter(|_| !base && !(map && route.via_import));
            let target = if let Some(name) = path {
                let key = (name.clone(), route.module);
                let found = match cache.entry(key.clone()) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(external(project, scope, &name, route.module)?)
                    }
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                };
                if visited.insert(key) {
                    if let Target::File { identity, .. } = found.target.as_ref() {
                        loaded.insert(identity.clone());
                    }
                    follow(&mut queue, &name, 0, &found.routes);
                }
                Arc::clone(&found.target)
            } else {
                unresolved("cannot map the script URL to a static file")
            };
            loads.push(Load {
                page: page.clone(),
                source: route.source,
                line: route.line,
                url: route.url,
                target,
            });
        }
    }
    let assembly = scope
        .assembly
        .as_ref()
        .map(|request| assembly::observe(project, request, &pages, &loaded))
        .transpose()?;
    Ok(Pages { loads, assembly })
}
