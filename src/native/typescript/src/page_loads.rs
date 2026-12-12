// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The script load graph rooted at a scanned HTML page (AD-2460).

use std::collections::BTreeMap;

use archkeel_facts::data::RuntimeSite;
use archkeel_facts::identity::outside_script_id;
use archkeel_facts::page_load::{PageLoad, PageLoadTarget, PageWrite};
use archkeel_snapshot::paths::{dirname, is_outside, join, within};

use crate::collection::{Collection, Script};
use crate::outside_page::{script_sources, PageScript};
use crate::references::{self, Form, Reference};
use crate::source::{Source, Span};
use crate::syntax::Parsers;

struct LoadSite {
    source: String,
    line: i64,
    url: Option<String>,
}

impl LoadSite {
    fn new(source: &str, line: i64, url: Option<String>) -> Self {
        Self {
            source: source.to_owned(),
            line,
            url,
        }
    }

    fn fact(self, page: &str, target: PageLoadTarget) -> PageLoad {
        PageLoad {
            page: page.to_owned(),
            source: self.source,
            line: self.line,
            url: self.url,
            target,
        }
    }
}

struct Page {
    base_uncertain: bool,
    import_map: bool,
    pending: Vec<(LoadSite, bool, bool)>,
    inspected: BTreeMap<(String, bool), Vec<PageWrite>>,
}

impl Collection<'_> {
    pub(crate) fn page_loads(&mut self, path: &str) {
        let data = self
            .assembly_page
            .as_ref()
            .filter(|(name, _)| name == path)
            .map(|(_, data)| data.clone())
            .or_else(|| self.snapshot.read(path));
        let Some(data) = data else {
            self.page_loads.push(
                LoadSite::new(path, 1, None).fact(path, unresolved("cannot read the HTML page")),
            );
            return;
        };
        if std::str::from_utf8(&data).is_err() {
            self.page_loads.push(
                LoadSite::new(path, 1, None)
                    .fact(path, unresolved("cannot decode the HTML page as UTF-8")),
            );
            return;
        }
        let breaks: Vec<_> = data
            .iter()
            .enumerate()
            .filter_map(|(at, byte)| (*byte == b'\n').then_some(at))
            .collect();
        let line =
            |at| i64::try_from(breaks.partition_point(|end| *end < at)).unwrap_or_default() + 1;
        let scripts = script_sources(&data);
        let mut page = Page {
            base_uncertain: scripts.base_uncertain,
            import_map: scripts.import_map,
            pending: Vec::new(),
            inspected: BTreeMap::new(),
        };
        for offset in scripts.gaps {
            self.page_loads.push(
                LoadSite::new(path, line(offset), None)
                    .fact(path, unresolved("uncertain HTML script context")),
            );
        }
        for (offset, script) in scripts.loaded {
            let line = line(offset);
            match script {
                PageScript::Source { module, url } => {
                    page.pending
                        .push((LoadSite::new(path, line, Some(url)), module, false))
                }
                PageScript::Inline { module, code, body } => {
                    let site = LoadSite::new(path, line, None);
                    let target =
                        self.inline_target(&mut page, &site, offset, &code, data.get(body), module);
                    self.mark_target(&target);
                    self.page_loads.push(site.fact(path, target));
                }
            }
        }
        if scripts
            .markup
            .iter()
            .any(|range| crate::unselected::page_with_other_code(&data[range.clone()]))
        {
            self.page_loads.push(LoadSite::new(path, 1, None).fact(
                path,
                unresolved("the HTML page can run code outside script elements"),
            ));
        }
        while let Some((site, module, import)) = page.pending.pop() {
            let target = self.page_target(&mut page, &site, module, import);
            self.mark_target(&target);
            self.page_loads.push(site.fact(path, target));
        }
    }

    fn mark_target(&mut self, target: &PageLoadTarget) {
        match target {
            PageLoadTarget::File { path, .. } => self.mark_standalone(path),
            PageLoadTarget::Unresolved(_) | PageLoadTarget::Inline { .. } => {}
        }
    }

    fn inline_target(
        &mut self,
        page: &mut Page,
        site: &LoadSite,
        start: usize,
        code: &[u8],
        body: Option<&[u8]>,
        module: bool,
    ) -> PageLoadTarget {
        if body.is_none_or(|body| !code.ends_with(body)) {
            return unresolved("cannot verify the inline script byte range");
        }
        let offset = site.line - 1;
        let Some(Script {
            mut writes,
            imports,
        }) = inspect(
            &mut self.parsers,
            code,
            module,
            (&site.source, Some(start), &site.source),
        )
        else {
            return unresolved("cannot parse the inline script");
        };
        page.imports(&site.source, offset, imports);
        for write in &mut writes {
            write.line += offset;
        }
        PageLoadTarget::Inline { writes }
    }

    fn page_target(
        &mut self,
        page: &mut Page,
        site: &LoadSite,
        module: bool,
        import: bool,
    ) -> PageLoadTarget {
        let Some(path) = site
            .url
            .as_deref()
            .and_then(|url| page.resolve(site, url, import))
        else {
            return unresolved("cannot map the script URL to a static file");
        };
        let Some(real) = self.snapshot.real(&path) else {
            return unresolved("cannot resolve the script file identity");
        };
        let mut outside = true;
        for root in &self.roots {
            let Some(root) = self.snapshot.real(root) else {
                return unresolved("cannot resolve the scan root identity");
            };
            if within(&root, &real) {
                outside = false;
            }
        }
        let key = (path.clone(), module);
        if let Some(writes) = page.inspected.get(&key) {
            return PageLoadTarget::File {
                path,
                outside_writes: writes.clone(),
            };
        }
        if !self.page_scripts.contains_key(&key) {
            let Some(data) = self.snapshot.read(&path) else {
                return unresolved("cannot read the script at its static URL");
            };
            let parsed = inspect(&mut self.parsers, &data, module, (&path, None, &real));
            self.page_scripts.insert(key.clone(), parsed);
        }
        let Some(script) = self.page_scripts[&key].clone() else {
            return unresolved("cannot parse the script at its static URL");
        };
        page.imports(&path, 0, script.imports);
        let outside_writes = if outside { script.writes } else { Vec::new() };
        page.inspected.insert(key, outside_writes.clone());
        PageLoadTarget::File {
            path,
            outside_writes,
        }
    }
}

impl Page {
    fn imports(&mut self, source: &str, offset: i64, imports: Vec<Reference>) {
        for import in imports {
            let url = match import.form {
                Form::Import | Form::Reexport | Form::DynamicImport => import.specifier,
                _ => None,
            };
            let site = LoadSite::new(source, import.span.line + offset, url);
            self.pending.push((site, true, true));
        }
    }

    fn resolve(&self, site: &LoadSite, url: &str, import: bool) -> Option<String> {
        if self.base_uncertain || import && self.import_map {
            return None;
        }
        let relative = url.starts_with("./") || url.starts_with("../");
        if (import && !relative)
            || url.is_empty()
            || url.starts_with('/')
            || url.split('/').any(str::is_empty)
            || url.bytes().any(|byte| {
                !byte.is_ascii()
                    || byte.is_ascii_whitespace()
                    || byte.is_ascii_control()
                    || matches!(byte, b':' | b'\\' | b'%' | b'?' | b'#' | b'&')
            })
        {
            return None;
        }
        let path = join(dirname(&site.source), url);
        (!is_outside(&path)).then_some(path)
    }
}

fn inspect(
    parsers: &mut Parsers,
    data: &[u8],
    module: bool,
    (path, inline_start, identity): (&str, Option<usize>, &str),
) -> Option<Script> {
    std::str::from_utf8(data).ok()?;
    let (tree, grammar) = if inline_start.is_some() {
        parsers.parse(false, data)?
    } else {
        let typescript = crate::source_input::classify_file(path)
            .is_some_and(|suffix| suffix.parser_typescript());
        parsers.parse_file(path, typescript, data)?
    };
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let source = Source::new(data);
    let syntax = crate::scan::scan(&grammar.kinds, &source, root);
    let imports = references::trusted(&source, root, &syntax).trusted;
    if !module
        && imports.iter().any(|site| {
            matches!(
                site.form,
                Form::Import | Form::Reexport | Form::ImportEquals
            )
        })
    {
        return None;
    }
    let writes = crate::outside_forms::writes_of(root, data, module);
    let opaque = crate::outside_forms::global_accesses(root, data, |node| {
        writes.iter().any(|write| {
            node.start_byte() >= write.span.bytes.start && node.end_byte() <= write.span.bytes.end
        })
    });
    let start = inline_start.unwrap_or_default();
    let observed = writes.into_iter().map(|write| {
        let site = (!write.opaque)
            .then(|| crate::outside_forms::runtime_site(root, &write.span, data, path))
            .flatten();
        measured_write(identity, start, write.span, site)
    });
    let missing = opaque
        .into_iter()
        .map(|span| measured_write(identity, start, span, None));
    Some(Script {
        writes: observed.chain(missing).collect(),
        imports,
    })
}

fn measured_write(path: &str, start: usize, span: Span, site: Option<RuntimeSite>) -> PageWrite {
    let position = format!("{start}:{}:{}", span.bytes.start, span.bytes.end);
    PageWrite {
        id: outside_script_id(path, &position),
        line: span.line,
        site,
    }
}

fn unresolved(reason: &str) -> PageLoadTarget {
    PageLoadTarget::Unresolved(reason.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::tests::{provenance, request};
    use archkeel_snapshot::test_tree::Tree;

    #[test]
    fn a_write_in_with_has_no_exact_page_site() {
        let mut parsers = Parsers::new();
        let source = b"function f(obj) { with (obj) { window.changed = 1; } } { let window; }";
        let script = inspect(&mut parsers, source, false, ("page.js", None, "page.js")).unwrap();
        assert!(script.writes.iter().any(|write| write.site.is_none()));
    }

    #[test]
    fn aliases_share_write_identity_but_keep_their_written_path() {
        let mut parsers = Parsers::new();
        let source = b"window.changed = 1;";
        let first = inspect(&mut parsers, source, false, ("one.js", None, "real.js")).unwrap();
        let second = inspect(&mut parsers, source, false, ("two.js", None, "real.js")).unwrap();
        assert_eq!(first.writes[0].id, second.writes[0].id);
        assert_eq!(first.writes[0].site.as_ref().unwrap().path, "one.js");
        assert_eq!(second.writes[0].site.as_ref().unwrap().path, "two.js");
    }

    #[test]
    fn page_loads_keep_written_routes_and_gaps_in_one_reply() {
        let tree = Tree::new(&[
            ("tsconfig.json", "{}"),
            ("src/app.ts", "export {};"),
            (
                "src/index.html",
                concat!(
                    "<template><script src='../unrelated.js'></script></template>\n",
                    "<script type='module' src='../Boot.js'></script>\n",
                    "<script src='missing.js'></script>"
                ),
            ),
            ("Boot.js", "import './dep.js';"),
            ("dep.js", "\nwindow.value = 1;"),
            ("unrelated.js", "window.value = 2;"),
        ]);
        let reply = crate::typed_reply(
            &request(&tree, true),
            provenance(),
            archkeel_facts::protocol::Version::V9,
            |_| Ok(()),
        )
        .unwrap();
        assert!(!reply
            .facts
            .inputs
            .iter()
            .any(|input| input.path == "unrelated.js"));
        let loads = reply.facts.page_loads.unwrap();
        assert_eq!(loads.len(), 4);
        assert!(loads.iter().all(|load| load.page == "src/index.html"));
        assert!(loads.iter().any(|load| load.line == 2
            && load.url.as_deref() == Some("../Boot.js")
            && load.target
                == PageLoadTarget::File {
                    path: "Boot.js".into(),
                    outside_writes: vec![]
                }));
        assert!(loads.iter().any(|load| load.source == "Boot.js"
            && load.url.as_deref() == Some("./dep.js")
            && matches!(&load.target, PageLoadTarget::File { path, outside_writes }
                if path == "dep.js"
                    && matches!(outside_writes.as_slice(), [write]
                        if write.line == 2 && write.site.as_ref().is_some_and(|site| site.path == *path)))));
        assert_eq!(
            loads
                .iter()
                .filter(|load| matches!(load.target, PageLoadTarget::Unresolved(_)))
                .count(),
            2
        );
    }

    #[test]
    fn shared_scripts_keep_loads_for_each_page() {
        let tree = Tree::new(&[
            ("tsconfig.json", "{}"),
            ("src/app.ts", "export {};"),
            (
                "src/a.html",
                "<script type='module' src='../boot.js'></script><script src='../boot.js'></script>",
            ),
            (
                "src/b.html",
                "<script type='module' src='../boot.js'></script><script src='../boot.js'></script>",
            ),
            ("boot.js", "import './dep.js';"),
            ("dep.js", "window.value = 1;"),
        ]);
        let reply = crate::typed_reply(
            &request(&tree, true),
            provenance(),
            archkeel_facts::protocol::Version::V9,
            |_| Ok(()),
        )
        .unwrap();
        let loads = reply.facts.page_loads.unwrap();
        for page in ["src/a.html", "src/b.html"] {
            assert_eq!(loads.iter().filter(|load| load.page == page).count(), 3);
            assert!(loads.iter().any(|load| load.page == page
                && load.source == "boot.js"
                && matches!(&load.target, PageLoadTarget::File { path, outside_writes }
                    if path == "dep.js" && outside_writes.len() == 1)));
        }
        let mut parsers = Parsers::new();
        let data = b"window.value = 1;";
        crate::parse::parse(&mut parsers, "src/app.js", data);
        let origin = ("src/app.js", None, "src/app.js");
        let read =
            |parsers: &mut Parsers, data: &[u8], module| inspect(parsers, data, module, origin);
        let classic = read(&mut parsers, data, false).unwrap().writes;
        assert_eq!(classic.len(), 1);
        for module in [true, false, true] {
            let writes = read(&mut parsers, data, module).unwrap().writes;
            assert_eq!(writes, classic);
        }
        assert_eq!(parsers.parse_calls, 1);
        assert!(read(&mut parsers, b"changed", true).is_none());
    }

    #[test]
    fn an_unreadable_page_leaves_a_gap() {
        let large = " ".repeat(usize::try_from(archkeel_snapshot::MAX_FILE_BYTES).unwrap() + 1);
        let tree = Tree::new(&[("tsconfig.json", "{}"), ("src/index.html", &large)]);
        let reply = crate::typed_reply(
            &request(&tree, true),
            provenance(),
            archkeel_facts::protocol::Version::V9,
            |_| Ok(()),
        )
        .unwrap();
        let loads = reply.facts.page_loads.unwrap();
        assert_eq!(loads.len(), 1);
        assert_eq!(loads[0].page, "src/index.html");
        assert!(matches!(loads[0].target, PageLoadTarget::Unresolved(_)));
    }
}
