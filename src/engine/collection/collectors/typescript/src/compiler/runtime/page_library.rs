// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the browser members that the DOM library of the compiler declares, less the allowed ones.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tsrs_ast::{Kind, Node, SymbolFlags};
use tsrs_checker::{Checker, Type, TypeFlags};
use tsrs_compiler::{Context, ProgramOptions, new_compiler_host, new_program};
use tsrs_core::{CompilerOptions, P, Tristate};
use tsrs_tsoptions::new_parsed_command_line;
use tsrs_vfs::{bundled, vfstest};

use super::page_table::{ALLOWED, ANYWHERE, Members};
use super::syntax::identifier;
use crate::compiler::inputs::{ROOT, Result};

/// The members of the DOM library that the table does not allow.
#[derive(Default)]
pub(in crate::compiler) struct Library {
    pub(super) interfaces: HashSet<&'static str>,
    pub(super) methods: HashSet<&'static str>,
    pub(super) properties: HashSet<&'static str>,
    pub(super) functions: HashSet<&'static str>,
    /// Each interface that can be a part of the page, with all its members.
    page: HashMap<&'static str, HashSet<&'static str>>,
    /// The members of a page interface that the table does not allow.
    page_methods: HashSet<&'static str>,
    page_properties: HashSet<&'static str>,
}

/// Each object that holds or changes the page inherits from one of these interfaces.
const PAGE_ROOTS: [&str; 5] = ["Node", "Window", "Location", "Range", "NamedNodeMap"];

/// The declared members of an interface and the interfaces that it extends.
#[derive(Default)]
struct Shape {
    members: Vec<(&'static str, bool)>,
    bases: Vec<&'static str>,
}

impl Shape {
    fn extend(&mut self, statement: P<Node>) {
        let members = statement.members().nodes().iter();
        self.members.extend(
            members.filter_map(|&m| Some((declared_name(m)?, m.kind() == Kind::MethodSignature))),
        );
        let bases = tsrs_ast::get_extends_heritage_clause_elements(statement);
        self.bases.extend(
            bases
                .iter()
                .filter_map(|&b| identifier(tsrs_ast::get_heritage_clause_element_name(b))),
        );
    }
}

fn ancestors(shapes: &HashMap<&'static str, Shape>, start: &'static str) -> Vec<&'static str> {
    let mut found = vec![start];
    let mut at = 0;
    while let Some(&name) = found.get(at) {
        for &base in shapes.get(name).map_or(&[][..], |s| &s.bases) {
            if !found.contains(&base) {
                found.push(base);
            }
        }
        at += 1;
    }
    found
}

pub(super) fn allowed(interface: &str, name: &str) -> bool {
    ANYWHERE.contains(&name)
        || ALLOWED
            .iter()
            .find(|(known, _)| *known == interface)
            .is_some_and(|(_, members)| match members {
                Members::All => true,
                Members::Only(names) => names.contains(&name),
            })
}

pub(super) fn declared_name(node: P<Node>) -> Option<&'static str> {
    node.name()
        .filter(|n| matches!(n.kind(), Kind::Identifier | Kind::StringLiteral))
        .map(|n| n.text())
}

/// The statements of the DOM library that the compiler bundles.
fn statements(context: &Context) -> Result<&'static [P<Node>]> {
    let name = format!("{}/lib.dom.d.ts", bundled::lib_path());
    let options = CompilerOptions {
        no_lib: Tristate::True,
        no_resolve: Tristate::True,
        types: Some(Vec::new()),
        ..Default::default()
    };
    let line = new_parsed_command_line(
        P::new(options),
        vec![name.clone()],
        Vec::new(),
        Default::default(),
    );
    let files = bundled::wrap_fs(vfstest::from_map([("/work/x", Vec::new())], true));
    let host = new_compiler_host(
        ROOT,
        Arc::new(files),
        &bundled::lib_path(),
        None,
        None,
        None,
    );
    let mut settings = ProgramOptions::new(P::new(line), host);
    settings.single_threaded = Tristate::True;
    let program = new_program(context, settings).map_err(|e| e.to_string())?;
    let source = program
        .get_source_file(&name)
        .ok_or("missing DOM library")?;
    Ok(source.statements().nodes())
}

impl Library {
    pub(in crate::compiler) fn read(context: &Context) -> Result<Self> {
        let mut library = Self::default();
        let mut shapes: HashMap<&'static str, Shape> = HashMap::new();
        for &statement in statements(context)? {
            let Some(owner) = declared_name(statement) else {
                continue;
            };
            match statement.kind() {
                Kind::InterfaceDeclaration => {
                    shapes.entry(owner).or_default().extend(statement);
                    library.interface(owner, statement);
                }
                Kind::FunctionDeclaration if !allowed("Window", owner) => {
                    library.functions.insert(owner);
                }
                _ => {}
            }
        }
        for &name in shapes.keys() {
            let line = ancestors(&shapes, name);
            if line.iter().any(|base| PAGE_ROOTS.contains(base)) {
                library.page_object(name, &line, &shapes);
            }
        }
        Ok(library)
    }

    fn interface(&mut self, owner: &'static str, statement: P<Node>) {
        self.interfaces.insert(owner);
        for &item in statement.members() {
            let Some(name) = declared_name(item).filter(|n| !allowed(owner, n)) else {
                continue;
            };
            match item.kind() {
                Kind::MethodSignature => self.methods.insert(name),
                _ => self.properties.insert(name),
            };
        }
    }

    /// Record all members of a page object, with the members of each interface that it extends.
    fn page_object(
        &mut self,
        name: &'static str,
        line: &[&'static str],
        shapes: &HashMap<&'static str, Shape>,
    ) {
        let members = line.iter().flat_map(|&base| {
            let shape = shapes.get(base).map_or(&[][..], |s| &s.members);
            shape
                .iter()
                .map(move |&(item, method)| (base, item, method))
        });
        let mut all = HashSet::new();
        for (base, item, method) in members {
            all.insert(item);
            if allowed(base, item) {
                continue;
            }
            if method {
                self.page_methods.insert(item);
            } else {
                self.page_properties.insert(item);
            }
        }
        self.page.insert(name, all);
    }

    /// A page object runs code by a method or by a write, never by a read of a property.
    pub(super) fn page_held(&self, name: &str, write: bool) -> bool {
        self.page_methods.contains(name) || write && self.page_properties.contains(name)
    }

    /// True when a page interface has every required member of the type.
    pub(super) fn fits_page(&self, checker: &mut Checker, owner: P<Type>) -> bool {
        let owner = checker.get_apparent_type_exported(owner);
        if owner.flags().contains(TypeFlags::Union) {
            return owner
                .types()
                .iter()
                .any(|&part| self.fits_page(checker, part));
        }
        let required: Vec<_> = checker
            .get_properties_of_type_exported(owner)
            .iter()
            .filter(|p| !p.flags().contains(SymbolFlags::Optional))
            .map(|p| p.name())
            .collect();
        self.page
            .values()
            .any(|members| required.iter().all(|name| members.contains(name)))
    }

    /// `used` is true when the element is written or called: only then an unproven owner is held.
    pub(super) fn page_type(&self, checker: &mut Checker, owner: P<Type>, used: bool) -> bool {
        let owner = checker.get_apparent_type_exported(owner);
        if owner.flags().contains(TypeFlags::Any) {
            return used;
        }
        if owner
            .flags()
            .intersects(TypeFlags::Union | TypeFlags::Intersection)
        {
            return owner
                .types()
                .iter()
                .any(|&part| self.page_type(checker, part, used));
        }
        owner.symbol().is_some_and(|symbol| {
            self.interfaces.contains(symbol.name())
                && !ALLOWED.iter().any(|(known, members)| {
                    *known == symbol.name() && matches!(members, Members::All)
                })
        })
    }
}
