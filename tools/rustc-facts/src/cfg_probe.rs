// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Experimental measurement of cfg-gated code before compiler expansion.

use rustc_ast::ast_traits::HasAttrs;
use rustc_ast::visit::{self, Visitor};
use rustc_ast::{AssocItem, Attribute, Expr, ForeignItem, Item, Stmt};
use rustc_errors::{emitter::SilentEmitter, DiagCtxt};
use rustc_middle::ty::TyCtxt;
use rustc_parse::lexer::StripTokens;
use rustc_session::parse::ParseSess;
use rustc_span::source_map::{FileLoader, FilePathMapping, RealFileLoader, SourceMap};
use rustc_span::sym;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) type ParsedFiles = Arc<Mutex<BTreeSet<PathBuf>>>;

pub(crate) struct SourceLoader(pub(crate) ParsedFiles);

impl FileLoader for SourceLoader {
    fn file_exists(&self, path: &Path) -> bool {
        RealFileLoader.file_exists(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<String> {
        let contents = RealFileLoader.read_file(path)?;
        self.0.lock().expect("parsed file inventory").insert(path.to_owned());
        Ok(contents)
    }

    fn read_binary_file(&self, path: &Path) -> io::Result<Arc<[u8]>> {
        RealFileLoader.read_binary_file(path)
    }

    fn current_directory(&self) -> io::Result<PathBuf> {
        RealFileLoader.current_directory()
    }
}

struct Scan<'a> {
    sm: &'a SourceMap,
}

impl Scan<'_> {
    fn attrs(&self, kind: &str, attrs: &[Attribute], span: rustc_span::Span) {
        for attr in attrs {
            if attr.has_name(sym::cfg) || attr.has_name(sym::cfg_attr) {
                let sm = self.sm;
                let loc = sm.lookup_char_pos(attr.span.lo());
                let start = sm.lookup_char_pos(span.lo());
                let end = sm.lookup_char_pos(span.hi());
                let text = sm.span_to_snippet(attr.span).unwrap_or_default();
                eprintln!(
                    "AK_CFG_PROBE\t{}\t{kind}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    std::process::id(),
                    loc.file.name.prefer_local_unconditionally(),
                    loc.line,
                    start.line,
                    start.col.0,
                    end.line,
                    end.col.0,
                    text.replace('\n', " ")
                );
            }
        }
    }
}

impl<'a> Visitor<'a> for Scan<'_> {
    fn visit_item(&mut self, item: &'a Item) {
        self.attrs("item", &item.attrs, item.span);
        visit::walk_item(self, item);
    }

    fn visit_assoc_item(&mut self, item: &'a AssocItem, ctxt: rustc_ast::visit::AssocCtxt) {
        self.attrs("item", &item.attrs, item.span);
        visit::walk_assoc_item(self, item, ctxt);
    }

    fn visit_foreign_item(&mut self, item: &'a ForeignItem) {
        self.attrs("item", &item.attrs, item.span);
        visit::walk_item(self, item);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.attrs("body", &expr.attrs, expr.span);
        visit::walk_expr(self, expr);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if !stmt.is_item() {
            self.attrs("body", stmt.attrs(), stmt.span);
        }
        visit::walk_stmt(self, stmt);
    }
}

struct HirScan<'tcx>(TyCtxt<'tcx>);

impl HirScan<'_> {
    fn span(&self, span: rustc_span::Span) {
        let sm = self.0.sess.source_map();
        let start = sm.lookup_char_pos(span.lo());
        let end = sm.lookup_char_pos(span.hi());
        let file =
            crate::items::absolute(&start.file.name.prefer_local_unconditionally().to_string());
        eprintln!(
            "AK_HIR_ITEM\t{}\t{}\t{}\t{}\t{}\t{}",
            std::process::id(),
            file,
            start.line,
            start.col.0,
            end.line,
            end.col.0
        );
    }
}

impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for HirScan<'tcx> {
    fn visit_item(&mut self, item: &'tcx rustc_hir::Item<'tcx>) {
        self.span(item.span);
    }
    fn visit_trait_item(&mut self, item: &'tcx rustc_hir::TraitItem<'tcx>) {
        self.span(item.span);
    }
    fn visit_impl_item(&mut self, item: &'tcx rustc_hir::ImplItem<'tcx>) {
        self.span(item.span);
    }
    fn visit_foreign_item(&mut self, item: &'tcx rustc_hir::ForeignItem<'tcx>) {
        self.span(item.span);
    }
}

pub fn inspect(tcx: TyCtxt<'_>, root: &str, parsed: &ParsedFiles) {
    tcx.hir_visit_all_item_likes_in_crate(&mut HirScan(tcx));
    for path in tcx.sess.file_depinfo.borrow().iter() {
        eprintln!("AK_CFG_DEPINFO\t{}", crate::items::absolute(path.as_str()));
    }
    let files: Vec<_> = parsed
        .lock()
        .expect("parsed file inventory")
        .iter()
        .filter_map(|file| {
            let path = crate::items::absolute(file.to_str()?);
            path.starts_with(root).then_some(path)
        })
        .collect();
    for file in files {
        let sm = Arc::new(SourceMap::new(FilePathMapping::empty()));
        let dcx = DiagCtxt::new(Box::new(SilentEmitter));
        let mut psess = ParseSess::with_dcx(dcx, Arc::clone(&sm));
        psess.edition = tcx.sess.psess.edition;
        let parser = rustc_parse::new_parser_from_file(
            &psess,
            std::path::Path::new(&file),
            StripTokens::ShebangAndFrontmatter,
            None,
        );
        let mut parser = match parser {
            Ok(parser) => parser,
            Err(errors) => {
                for error in errors {
                    error.cancel();
                }
                eprintln!("AK_CFG_UNCLASSIFIED\t{file}");
                continue;
            }
        };
        match parser.parse_crate_mod() {
            Ok(krate) if psess.dcx().has_errors().is_none() => {
                visit::walk_crate(&mut Scan { sm: &sm }, &krate);
            }
            Ok(_) => eprintln!("AK_CFG_UNCLASSIFIED\t{file}"),
            Err(error) => {
                error.cancel();
                eprintln!("AK_CFG_UNCLASSIFIED\t{file}");
            }
        };
    }
}
