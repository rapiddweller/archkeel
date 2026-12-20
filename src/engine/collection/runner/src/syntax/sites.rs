// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Select declarations whose lexical scope fits the flat source inventory.

use std::ops::Range;

use archkeel_facts::envelope::Profile;
use archkeel_java_collector as java;
use archkeel_kotlin_collector as kotlin;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Class,
    Method,
    Function,
    Gap,
}

pub(super) struct Declaration {
    pub(super) name: Range<usize>,
    pub(super) owner: Option<Range<usize>>,
    pub(super) kind: Kind,
}

impl Declaration {
    fn gap(name: Range<usize>) -> Self {
        Self {
            name,
            owner: None,
            kind: Kind::Gap,
        }
    }
}

pub(super) fn declarations(profile: Profile, source: &str) -> Result<Vec<Declaration>, String> {
    match profile {
        Profile::Java => java_declarations(source),
        Profile::Kotlin => kotlin_declarations(source),
        _ => Err("expected a Java or Kotlin profile".to_owned()),
    }
}

fn java_declarations(source: &str) -> Result<Vec<Declaration>, String> {
    use java::Kind as J;

    let syntax = java::collect(source).map_err(|error| format!("Java parser: {error:?}"))?;
    let mut result = Vec::new();
    if syntax.has_errors {
        result.push(Declaration::gap(0..0));
    }
    // Sites arrive in tree order. A nested type or anonymous class must
    // never contribute methods to the enclosing named class.
    let mut scopes: Vec<(usize, Option<Range<usize>>)> = Vec::new();
    for site in syntax.sites {
        while scopes
            .last()
            .is_some_and(|(end, _)| *end <= site.extent.start)
        {
            scopes.pop();
        }
        let name = site.name;
        let end = site.extent.end;
        match site.kind {
            J::Class if scopes.is_empty() => {
                scopes.push((end, Some(name.clone())));
                result.push(Declaration {
                    name,
                    owner: None,
                    kind: Kind::Class,
                });
            }
            J::Method => {
                if let Some((_, Some(owner))) = scopes.last() {
                    result.push(Declaration {
                        name,
                        owner: Some(owner.clone()),
                        kind: Kind::Method,
                    });
                } else {
                    result.push(Declaration::gap(name));
                }
                scopes.push((end, None));
            }
            J::Class | J::Interface | J::Record | J::Enum | J::Annotation | J::Constructor => {
                result.push(Declaration::gap(name));
                scopes.push((end, None));
            }
            J::ConstructorCall => scopes.push((end, None)),
            J::Import { .. } | J::Package | J::Module | J::Call => {}
        }
    }
    Ok(result)
}

fn kotlin_declarations(source: &str) -> Result<Vec<Declaration>, String> {
    use kotlin::{Declaration as K, Syntax};

    let sites = kotlin::collect(source).map_err(|error| format!("Kotlin parser: {error:?}"))?;
    let mut result = Vec::new();
    // An unnamed companion object is a gap and has no enclosing index
    // of its own. Its members cannot belong to the surrounding class.
    let mut gap_end = 0;
    for site in &sites {
        let (kind, name) = match &site.syntax {
            Syntax::Gap => {
                gap_end = gap_end.max(site.span.end);
                result.push(Declaration::gap(site.span.clone()));
                continue;
            }
            Syntax::Definition(kind, name) => (*kind, name.clone()),
            Syntax::Package(_) | Syntax::Annotation | Syntax::Import { .. } | Syntax::Call(_) => {
                continue
            }
        };
        if site.span.start < gap_end {
            continue;
        }
        let (kind, owner) = match (kind, site.enclosing) {
            (K::Class, None) => (Kind::Class, None),
            (K::Function, None) => (Kind::Function, None),
            (K::Function, Some(index)) => match sites.get(index) {
                Some(kotlin::Site {
                    enclosing: None,
                    syntax: Syntax::Definition(K::Class, owner),
                    ..
                }) => (Kind::Method, Some(owner.clone())),
                _ => (Kind::Gap, None),
            },
            (K::Class, Some(_))
            | (K::Interface | K::Object | K::TypeAlias | K::Property | K::EnumEntry, _) => {
                (Kind::Gap, None)
            }
        };
        result.push(Declaration { name, owner, kind });
    }
    Ok(result)
}
