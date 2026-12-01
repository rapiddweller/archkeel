use rustc_ast::visit::{self, Visitor};
use rustc_ast::ast_traits::HasAttrs;
use rustc_ast::{Attribute, Expr, Item, Stmt};
use rustc_middle::ty::TyCtxt;
use rustc_parse::lexer::StripTokens;
use rustc_span::{sym, FileName};

struct Scan<'a> {
    tcx: TyCtxt<'a>,
}

impl Scan<'_> {
    fn attrs(&self, kind: &str, attrs: &[Attribute], span: rustc_span::Span) {
        for attr in attrs {
            if attr.has_name(sym::cfg) || attr.has_name(sym::cfg_attr) {
                let sm = self.tcx.sess.source_map();
                let loc = sm.lookup_char_pos(attr.span.lo());
                let text = sm.span_to_snippet(attr.span).unwrap_or_default();
                eprintln!("AK_CFG_PROBE\t{}\t{kind}\t{}\t{}\t{}\t{}\t{}", std::process::id(), loc.file.name.prefer_local_unconditionally(), loc.line, span.lo().0, span.hi().0, text.replace('\n', " "));
            }
        }
    }
}

impl<'a> Visitor<'a> for Scan<'_> {
    fn visit_item(&mut self, item: &'a Item) {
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

struct HirScan;

impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for HirScan {
    fn visit_item(&mut self, item: &'tcx rustc_hir::Item<'tcx>) {
        eprintln!("AK_HIR_ITEM\t{}\t{}\t{}", std::process::id(), item.span.lo().0, item.span.hi().0);
    }
}

pub fn inspect(tcx: TyCtxt<'_>, root: &str) {
    tcx.hir_visit_all_item_likes_in_crate(&mut HirScan);
    let sm = tcx.sess.source_map();
    let files: Vec<_> = sm.files().iter().filter_map(|file| {
        let FileName::Real(name) = &file.name else { return None };
        let path = crate::items::absolute(name.local_path()?.to_str()?);
        path.starts_with(root).then_some(path)
    }).collect();
    for file in files {
        let Ok(mut parser) = rustc_parse::new_parser_from_file(
            &tcx.sess.psess, std::path::Path::new(&file), StripTokens::ShebangAndFrontmatter, None,
        ) else { continue };
        if let Ok(krate) = parser.parse_crate_mod() {
            visit::walk_crate(&mut Scan { tcx }, &krate);
        }
    }
}
