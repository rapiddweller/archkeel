// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The cfg-gated items of the source that the compiler parsed (AD-2406).
//!
//! The parser reads each Rust source before cfg removal. An item is built when the compiler's own item
//! tree holds an item with the same span. Known limits are in the decision record: cfg inside a macro
//! body, cfg in `include!` files, `cfg_attr`, and cfg on expressions and statements.

use rustc_ast::ast_traits::HasAttrs;
use rustc_ast::visit::{self, Visitor};
use rustc_ast::{AssocItem, Attribute, ForeignItem, Item, MetaItemInner};
use rustc_errors::{emitter::SilentEmitter, DiagCtxt};
use rustc_middle::ty::TyCtxt;
use rustc_parse::lexer::StripTokens;
use rustc_session::parse::ParseSess;
use rustc_span::source_map::{FileLoader, FilePathMapping, RealFileLoader, SourceMap};
use rustc_span::{sym, SourceFileHash, SourceFileHashAlgorithm, Span};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) type ParsedFiles = Arc<Mutex<BTreeSet<PathBuf>>>;
pub(crate) type BinaryFiles = Arc<Mutex<BTreeMap<PathBuf, SourceFileHash>>>;

/// Records each file that the compiler reads as Rust source. `include_str!` reads another way.
pub(crate) struct SourceLoader(pub(crate) ParsedFiles, pub(crate) BinaryFiles);

impl FileLoader for SourceLoader {
    fn file_exists(&self, path: &Path) -> bool {
        RealFileLoader.file_exists(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<String> {
        let contents = RealFileLoader.read_file(path)?;
        if let Ok(mut files) = self.0.lock() {
            files.insert(path.to_owned());
        }
        Ok(contents)
    }

    fn read_binary_file(&self, path: &Path) -> io::Result<Arc<[u8]>> {
        let contents = RealFileLoader.read_binary_file(path)?;
        let hash = SourceFileHash::new_in_memory(SourceFileHashAlgorithm::Sha256, &contents);
        let path = PathBuf::from(crate::items::absolute(&path.display().to_string()));
        let mut files = self
            .1
            .lock()
            .map_err(|_| io::Error::other("binary source lock is poisoned"))?;
        if files.insert(path, hash).is_some_and(|old| old != hash) {
            return Err(io::Error::other(
                "a binary source changed during compilation",
            ));
        }
        Ok(contents)
    }

    fn current_directory(&self) -> io::Result<PathBuf> {
        RealFileLoader.current_directory()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Platform,
    Test,
    Other,
}

/// `windows`, `unix`, `target_os`, `target_family`, and `not` or `any` of them are platform conditions.
/// `test` is test code. Everything else, also a mix, is another condition.
fn classify(inner: &MetaItemInner) -> Class {
    let list = inner.meta_item_list();
    let all = |list: &[MetaItemInner], want: Class| list.iter().all(|one| classify(one) == want);
    match (inner.name(), list) {
        (Some(name), None) if name == sym::windows || name == sym::unix => Class::Platform,
        (Some(name), None) if name == sym::test => Class::Test,
        (Some(name), None) if name == sym::target_os || name == sym::target_family => {
            if inner.value_str().is_some() {
                Class::Platform
            } else {
                Class::Other
            }
        }
        (Some(name), Some(list)) if name == sym::not => {
            if all(list, Class::Platform) && list.len() == 1 {
                Class::Platform
            } else {
                Class::Other
            }
        }
        (Some(name), Some(list)) if name == sym::any => {
            // Test code is outside the scope, so an arm `test` adds nothing to the production build.
            let known =
                |one: &MetaItemInner| matches!(classify(one), Class::Platform | Class::Test);
            if list.is_empty() || !list.iter().all(known) {
                Class::Other
            } else if all(list, Class::Test) {
                Class::Test
            } else {
                Class::Platform
            }
        }
        (Some(name), Some(list)) if name == sym::all => {
            if list.iter().any(|one| classify(one) == Class::Test) {
                Class::Test
            } else if !list.is_empty() && all(list, Class::Platform) {
                Class::Platform
            } else {
                Class::Other
            }
        }
        _ => Class::Other,
    }
}

type Position = (String, usize, usize, usize, usize);

/// One gated item as the compiler parser saw it.
pub(crate) struct Gate {
    position: Position,
    class: Class,
    cfg: String,
    built: bool,
}

struct Scan<'a> {
    sm: &'a SourceMap,
    file: &'a str,
    found: Vec<Gate>,
}

impl Scan<'_> {
    fn position(&self, span: Span) -> Position {
        let (start, end) = (
            self.sm.lookup_char_pos(span.lo()),
            self.sm.lookup_char_pos(span.hi()),
        );
        (
            self.file.to_owned(),
            start.line,
            start.col.0,
            end.line,
            end.col.0,
        )
    }

    fn gate(&mut self, attrs: &[Attribute], span: Span) {
        let mut class = None;
        let mut text = Vec::new();
        for attr in attrs {
            let mut classes = Vec::new();
            let list = attr.meta_item_list();
            conditions(attr.has_name(sym::cfg_attr), list.as_deref(), &mut classes);
            if attr.has_name(sym::cfg) {
                classes.extend(self.cfg_class(attr));
            }
            if classes.is_empty() {
                continue;
            }
            for one in classes {
                class = Some(match (class, one) {
                    (Some(Class::Test), _) | (_, Class::Test) => Class::Test,
                    (Some(Class::Other), _) | (_, Class::Other) => Class::Other,
                    _ => Class::Platform,
                });
            }
            let snippet = self.sm.span_to_snippet(attr.span).unwrap_or_default();
            text.push(
                snippet
                    .trim_start_matches("#[")
                    .trim_end_matches(']')
                    .to_owned(),
            );
        }
        if let Some(class) = class {
            self.found.push(Gate {
                position: self.position(span),
                class,
                cfg: text.join(", "),
                built: false,
            });
        }
    }

    fn cfg_class(&self, attr: &Attribute) -> Vec<Class> {
        let Some(list) = attr.meta_item_list() else {
            return Vec::new();
        };
        match list.iter().map(classify).collect::<Vec<_>>().as_slice() {
            [one] => vec![*one],
            _ => vec![Class::Other],
        }
    }
}

/// The classes of the conditions that a `cfg_attr` adds to its item: its own condition and each `cfg`
/// that it applies, also in a nested `cfg_attr`. A `cfg_attr` that applies no `cfg` adds none.
fn conditions(is_cfg_attr: bool, list: Option<&[MetaItemInner]>, classes: &mut Vec<Class>) {
    let Some(list) = list.filter(|_| is_cfg_attr) else {
        return;
    };
    let mut inner = Vec::new();
    for item in list.iter().skip(1) {
        match item.name() {
            Some(name) if name == sym::cfg => {
                let one = item.meta_item_list().map(|list| {
                    match list.iter().map(classify).collect::<Vec<_>>().as_slice() {
                        [one] => *one,
                        _ => Class::Other,
                    }
                });
                inner.push(one.unwrap_or(Class::Other));
            }
            Some(name) if name == sym::cfg_attr => {
                conditions(true, item.meta_item_list(), &mut inner);
            }
            _ => {}
        }
    }
    if let Some(condition) = list.first().filter(|_| !inner.is_empty()) {
        classes.push(classify(condition));
    }
    classes.extend(inner);
}

impl<'a> Visitor<'a> for Scan<'_> {
    fn visit_item(&mut self, item: &'a Item) {
        self.gate(&item.attrs, item.span);
        visit::walk_item(self, item);
    }

    fn visit_assoc_item(&mut self, item: &'a AssocItem, ctxt: rustc_ast::visit::AssocCtxt) {
        self.gate(&item.attrs, item.span);
        visit::walk_assoc_item(self, item, ctxt);
    }

    fn visit_foreign_item(&mut self, item: &'a ForeignItem) {
        self.gate(item.attrs(), item.span);
        visit::walk_item(self, item);
    }
}

struct Built<'tcx>(TyCtxt<'tcx>, BTreeSet<Position>);

impl Built<'_> {
    fn add(&mut self, span: Span) {
        let sm = self.0.sess.source_map();
        let (start, end) = (sm.lookup_char_pos(span.lo()), sm.lookup_char_pos(span.hi()));
        let file =
            crate::items::absolute(&start.file.name.prefer_local_unconditionally().to_string());
        self.1
            .insert((file, start.line, start.col.0, end.line, end.col.0));
    }
}

impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Built<'tcx> {
    fn visit_item(&mut self, item: &'tcx rustc_hir::Item<'tcx>) {
        self.add(item.span);
    }
    fn visit_trait_item(&mut self, item: &'tcx rustc_hir::TraitItem<'tcx>) {
        self.add(item.span);
    }
    fn visit_impl_item(&mut self, item: &'tcx rustc_hir::ImplItem<'tcx>) {
        self.add(item.span);
    }
    fn visit_foreign_item(&mut self, item: &'tcx rustc_hir::ForeignItem<'tcx>) {
        self.add(item.span);
    }
}

static GATES: Mutex<Vec<Gate>> = Mutex::new(Vec::new());

/// Read the gated items of this unit before the facts file is written. A file that does not parse alone
/// (an `include!` of an expression) has no inventory: a stated limit.
pub(crate) fn inspect(tcx: TyCtxt<'_>, root: &str, parsed: &ParsedFiles) {
    let mut built = Built(tcx, BTreeSet::new());
    tcx.hir_visit_all_item_likes_in_crate(&mut built);
    let files: Vec<String> = match parsed.lock() {
        Ok(files) => files
            .iter()
            .filter_map(|file| {
                let path = crate::items::absolute(file.to_str()?);
                path.starts_with(root).then_some(path)
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    let mut gates = Vec::new();
    for file in files {
        #[expect(
            clippy::arc_with_non_send_sync,
            reason = "ParseSess requires Arc<SourceMap>"
        )]
        let sm = Arc::new(SourceMap::new(FilePathMapping::empty()));
        let dcx = DiagCtxt::new(Box::new(SilentEmitter));
        let mut psess = ParseSess::with_dcx(dcx, Arc::clone(&sm));
        psess.edition = tcx.sess.psess.edition;
        let parser = rustc_parse::new_parser_from_file(
            &psess,
            Path::new(&file),
            StripTokens::ShebangAndFrontmatter,
            None,
        );
        match parser {
            Ok(mut parser) => match parser.parse_crate_mod() {
                Ok(krate) if psess.dcx().has_errors().is_none() => {
                    let mut scan = Scan {
                        sm: &sm,
                        file: &file,
                        found: Vec::new(),
                    };
                    visit::walk_crate(&mut scan, &krate);
                    gates.extend(scan.found);
                }
                Ok(_) => {}
                Err(error) => error.cancel(),
            },
            Err(errors) => errors.into_iter().for_each(|error| error.cancel()),
        };
    }
    for gate in &mut gates {
        gate.built = built.1.contains(&gate.position);
    }
    // An item inside an unbuilt item is part of it: one row for the outermost.
    let unbuilt: Vec<Position> = gates
        .iter()
        .filter(|gate| !gate.built)
        .map(|gate| gate.position.clone())
        .collect();
    gates.retain(|gate| {
        let (file, l1, c1, l2, c2) = &gate.position;
        !unbuilt.iter().any(|(f, a1, b1, a2, b2)| {
            f == file
                && (a1, b1) <= (l1, c1)
                && (l2, c2) <= (a2, b2)
                && (a1, b1, a2, b2) != (l1, c1, l2, c2)
        })
    });
    if let Ok(mut stored) = GATES.lock() {
        *stored = gates;
    }
}

/// The `cfg_gate` records: the position under the scan root, the class, the condition and whether this unit built it.
pub(crate) fn rows(root: &str, names: &mut crate::names::Names) -> Vec<String> {
    let Ok(gates) = GATES.lock() else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for gate in gates.iter() {
        let (file, line, col, end_line, end_col) = &gate.position;
        let Some(relative) = file.strip_prefix(root) else {
            continue;
        };
        let relative = names.text(relative);
        let cfg = names.text(&gate.cfg);
        lines.push(format!(
            "{{\"k\":\"cfg_gate\",\"file\":{relative},\"line\":{line},\"col\":{col},\"end_line\":{end_line},\"end_col\":{end_col},\"platform\":{},\"test\":{},\"cfg\":{cfg},\"built\":{}}}",
            gate.class == Class::Platform,
            gate.class == Class::Test,
            gate.built
        ));
    }
    lines
}
