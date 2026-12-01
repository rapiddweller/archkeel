// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts of one site and the one constructor that lists all of them (`sites.rs` collects them).

use crate::ancestors::Shadow;
use crate::site_paths::Text;
use crate::site_syntax::{ReceiverKind, Target};
use crate::source::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum SiteKind {
    Call,
    New,
    Reference,
}

impl SiteKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            SiteKind::Call => "call",
            SiteKind::New => "new",
            SiteKind::Reference => "reference",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SiteUse {
    Type,
    Value,
    Member,
}

/// The text of a site: a node, or a receiver and a name that a reference joins with a dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Expression {
    Node(Text),
    Member(Text, Text),
}

/// A call, a `new` or a reference. The texts are ranges of the file and the paths and names are
/// shared (`site_paths.rs`, `site_names.rs`), so a site costs the same for any chain around it.
#[cfg_attr(not(feature = "dump"), allow(dead_code))]
pub(crate) struct Site {
    pub kind: SiteKind,
    pub expression: Expression,
    pub span: Span,
    /// The definition that holds the site: its name, line and column are in `Scopes`.
    pub scope: Option<u32>,
    /// The containing syntax and the read's offset within it, independent of source lines.
    pub anchor: Option<(Text, usize)>,
    pub assigned_name: Option<Text>,
    pub name: Option<Text>,
    pub receiver: Option<Text>,
    pub computed: bool,
    pub shadow: Shadow,
    pub scope_ambiguous: bool,
    pub assignment_span: Option<Span>,
    pub assignment_annotation: Option<String>,
    /// A scope below the module declares the name of the site (AD-512; `site_local.rs`).
    pub local: bool,
    pub initializer: Option<Text>,
    pub usage: SiteUse,
    pub receiver_kind: ReceiverKind,
    pub path: Option<u32>,
    pub script_free: bool,
    /// The frame proves the name is free even in syntax that limits runtime resolution.
    pub written_free: bool,
    pub script_escape: bool,
    /// The frame and the first name of the path, when only the frames can still veto the site.
    pub free: Option<(u32, Text)>,
    /// A shorthand property counts as a reference in a script only.
    pub shorthand: bool,
}

/// What every site has. `Site::new` is the one place that lists all fields; a caller sets the
/// few that only its kind has.
pub(crate) struct Common {
    pub kind: SiteKind,
    pub expression: Expression,
    pub span: Span,
    pub scope: Option<u32>,
    pub shadow: Shadow,
    pub named: Target,
    pub path: Option<u32>,
    pub free: Option<(u32, Text)>,
}

impl Site {
    /// The last scope of the site's shadow chain.
    pub(crate) fn shadow_chain(&self) -> Option<u32> {
        self.shadow.chain
    }

    pub(crate) fn new(common: Common) -> Self {
        let Common {
            kind,
            expression,
            span,
            scope,
            shadow,
            named,
            path,
            free,
        } = common;
        Self {
            kind,
            expression,
            span,
            scope,
            anchor: None,
            assigned_name: None,
            name: named.name,
            receiver: named.receiver,
            computed: named.computed,
            shadow,
            scope_ambiguous: false,
            assignment_span: None,
            assignment_annotation: None,
            local: false,
            initializer: None,
            usage: SiteUse::Value,
            receiver_kind: named.receiver_kind,
            path,
            script_free: false,
            written_free: false,
            script_escape: false,
            free,
            shorthand: false,
        }
    }
}

/// A string that an equality or a `case` writes, and the definition that holds it.
#[cfg_attr(not(feature = "dump"), allow(dead_code))]
pub(crate) struct Comparison {
    pub span: Span,
    pub scope: Option<u32>,
}
