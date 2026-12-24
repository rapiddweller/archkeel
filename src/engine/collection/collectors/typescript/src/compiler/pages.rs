// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve exact browser URLs and measure each script in its own compiler context.

mod assembly;
mod script;
use script::inspect;

use super::inputs::{Result, Scope};
use super::location::Gap;
use super::project::Project;
use super::runtime::Effect;
use crate::page_loads::{
    Load, PageInput, PageState as State, Pages, ScriptCode as Code, Target, Write,
};
use crate::runtime::{Kind as EffectKind, page_member_reason};
use archkeel_source::paths::{dirname, is_outside, join, within};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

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

/// The held browser members of a script, by line. They are causes and not written operations.
fn held(effects: &mut Vec<Effect>, offset: i64) -> Vec<(i64, String)> {
    let mut held = Vec::new();
    effects.retain(|effect| {
        let EffectKind::PageMember(name) = effect.kind else {
            return true;
        };
        held.push((
            effect.operation.place.line + offset,
            page_member_reason(name),
        ));
        false
    });
    held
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
    held: Vec<(i64, String)>,
}

fn unresolved(reason: &'static str) -> Arc<Target> {
    Arc::new(Target::Unresolved {
        reason: reason.to_owned(),
    })
}

fn external(project: &Project<'_>, scope: &Scope, name: &str, module: bool) -> Result<Observed> {
    let Some(code) = project.page_text(name) else {
        return Ok(Observed {
            target: unresolved("cannot resolve the script or scan root identity"),
            routes: vec![],
            held: vec![],
        });
    };
    let Some(mut facts) = inspect(project, &code, module, None)? else {
        return Ok(Observed {
            target: unresolved("cannot parse the script at its static URL"),
            routes: vec![],
            held: vec![],
        });
    };
    let identity = project.identity(name);
    let inside = scope.roots.iter().any(|root| within(root, &identity));
    let mut held = held(&mut facts.effects, 0);
    if inside {
        held.clear();
    }
    let writes = if inside {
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
        held,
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
        documents,
        other_code,
        ..
    } = &input.state
    else {
        return Err("missing page context".into());
    };
    for &line in gaps {
        push(line, unresolved("uncertain HTML script context"))
    }
    // AD-4460: the collector does not follow the document, so its scripts stay unmeasured.
    for &line in documents {
        push(
            line,
            unresolved("the HTML page loads another document that can reach its scripts"),
        )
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
                if body.is_empty() {
                    // An empty script has not run: text that a script adds later runs.
                    push(
                        line,
                        unresolved("an empty script element can receive code at run time"),
                    );
                }
                let code = "\n".repeat(*prefix_lines)
                    + content.get(body.clone()).ok_or("invalid script range")?;
                let Some(mut facts) = inspect(project, &code, script.module, None)? else {
                    push(line, unresolved("cannot parse the inline script"));
                    continue;
                };
                follow(&mut queue, page, line - 1, &facts.routes);
                for (at, reason) in held(&mut facts.effects, line - 1) {
                    push(at, Arc::new(Target::Unresolved { reason }));
                }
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

pub(in crate::compiler) fn collect(
    project: &Project<'_>,
    scope: &Scope,
    gaps: &mut Vec<Gap>,
) -> Result<Pages> {
    let mut loads = Vec::new();
    let mut scripts = Scripts {
        project,
        scope,
        loaded: BTreeSet::new(),
        cache: BTreeMap::new(),
    };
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
        let queue = page_scripts(project, input, &content, &mut loads)?;
        scripts.resolve(page, queue, base, map, &mut loads)?;
    }
    let assembly = scope
        .assembly
        .as_ref()
        .map(|request| assembly::observe(project, request, &pages, &scripts.loaded))
        .transpose()?;
    Ok(Pages { loads, assembly })
}

struct Scripts<'a> {
    project: &'a Project<'a>,
    scope: &'a Scope,
    loaded: BTreeSet<String>,
    cache: BTreeMap<(String, bool), Observed>,
}

impl Scripts<'_> {
    fn load(
        &mut self,
        name: String,
        module: bool,
        visited: &mut BTreeSet<(String, bool)>,
        queue: &mut Vec<Route>,
        loads: &mut Vec<Load>,
        page: &str,
    ) -> Result<Arc<Target>> {
        let key = (name.clone(), module);
        let found = match self.cache.entry(key.clone()) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(external(self.project, self.scope, &name, module)?)
            }
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        if visited.insert(key) {
            if let Target::File { identity, .. } = found.target.as_ref() {
                self.loaded.insert(identity.clone());
            }
            follow(queue, &name, 0, &found.routes);
            loads.extend(found.held.iter().map(|(line, reason)| Load {
                page: page.to_owned(),
                source: name.clone(),
                line: *line,
                url: None,
                target: Arc::new(Target::Unresolved {
                    reason: reason.clone(),
                }),
            }));
        }
        Ok(Arc::clone(&found.target))
    }

    fn resolve(
        &mut self,
        page: &str,
        mut queue: Vec<Route>,
        base_uncertain: bool,
        import_map: bool,
        loads: &mut Vec<Load>,
    ) -> Result<()> {
        let mut visited = BTreeSet::new();
        while let Some(route) = queue.pop() {
            let path = route
                .path()
                .filter(|_| !base_uncertain && !(import_map && route.via_import));
            let target = if let Some(name) = path {
                self.load(name, route.module, &mut visited, &mut queue, loads, page)?
            } else {
                unresolved("cannot map the script URL to a static file")
            };
            loads.push(Load {
                page: page.to_owned(),
                source: route.source,
                line: route.line,
                url: route.url,
                target,
            });
        }
        Ok(())
    }
}
