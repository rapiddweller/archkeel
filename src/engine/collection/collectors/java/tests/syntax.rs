// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Exercise the Java grammar with no resolver or project build.

use archkeel_java_collector::{collect, Failure, Kind};

fn sites(source: &str) -> Result<Vec<(Kind, &str)>, Failure> {
    let syntax = collect(source)?;
    assert!(!syntax.has_errors);
    assert_eq!(syntax, collect(source)?);
    Ok(syntax
        .sites
        .into_iter()
        .map(|site| {
            assert!(site.extent.start <= site.name.start && site.name.end <= site.extent.end);
            (site.kind, &source[site.name])
        })
        .collect())
}

#[test]
fn discriminates_package_and_import_names() -> Result<(), Failure> {
    let source = "@Anno package com.demo; import java.util.List; import static a.b.C.*;";
    assert_eq!(
        sites(source)?,
        [
            (Kind::Package, "com.demo"),
            (
                Kind::Import {
                    is_static: false,
                    wildcard: false
                },
                "java.util.List"
            ),
            (
                Kind::Import {
                    is_static: true,
                    wildcard: true
                },
                "a.b.C"
            )
        ]
    );
    Ok(())
}

#[test]
fn module_descriptor() -> Result<(), Failure> {
    assert_eq!(
        sites("open module com.demo { exports com.demo.api; }")?,
        [(Kind::Module, "com.demo")]
    );
    Ok(())
}

#[test]
fn nested_types_and_compact_constructor() -> Result<(), Failure> {
    assert_eq!(
        sites("interface A { record R(int x) { R {} } enum E { X } @interface B {} }")?,
        [
            (Kind::Interface, "A"),
            (Kind::Record, "R"),
            (Kind::Constructor, "R"),
            (Kind::Enum, "E"),
            (Kind::Annotation, "B")
        ]
    );
    Ok(())
}

#[test]
fn preserves_duplicate_sites_and_utf8_offsets() -> Result<(), Failure> {
    let source = "class Café { void f() { π.go(); π.go(); } }";
    let syntax = collect(source)?;
    let calls: Vec<_> = syntax
        .sites
        .iter()
        .filter(|s| s.kind == Kind::Call)
        .map(|s| s.name.start)
        .collect();
    assert_eq!(
        calls,
        source
            .match_indices("go")
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn constructor_and_nested_calls() -> Result<(), Failure> {
    assert_eq!(
        sites("class A { A(){ super(); new B(f()).g(); } }")?,
        [
            (Kind::Class, "A"),
            (Kind::Constructor, "A"),
            (Kind::ConstructorCall, "super"),
            (Kind::Call, "g"),
            (Kind::ConstructorCall, "B"),
            (Kind::Call, "f")
        ]
    );
    Ok(())
}

#[test]
fn ignores_literals_and_comments() -> Result<(), Failure> {
    assert_eq!(
        sites(r#"class C { String s = "call()"; /* class X { } */ }"#)?,
        [(Kind::Class, "C")]
    );
    Ok(())
}

#[test]
fn recovery_keeps_intact_sites_distinct_from_empty_input() -> Result<(), Failure> {
    assert!(sites("")?.is_empty());
    let source = "class Intact {} class Broken {";
    let parsed = collect(source)?;
    assert!(parsed.has_errors);
    assert!(parsed
        .sites
        .iter()
        .any(|s| s.kind == Kind::Class && &source[s.name.clone()] == "Intact"));
    Ok(())
}

#[test]
fn broken_package_does_not_assign_a_prefix_to_an_intact_type() -> Result<(), Failure> {
    let source = "package a/b; class C {}";
    let parsed = collect(source)?;
    assert!(parsed.has_errors);
    assert_eq!(parsed.sites.len(), 1);
    assert_eq!(parsed.sites[0].kind, Kind::Class);
    assert_eq!(&source[parsed.sites[0].name.clone()], "C");
    Ok(())
}
