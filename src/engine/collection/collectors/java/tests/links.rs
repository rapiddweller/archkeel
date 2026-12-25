// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A call links only when its written names select one declaration.

use std::path::PathBuf;

use archkeel_facts::envelope::Dirty;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{JavaRequest, JavaSettings, Scope, SourceInput};

/// Collect the files `(path, text)` and return each link as
/// `expression line -> target line binding`. The first file is `src/A.java`.
fn linked(name: &str, files: &[(&str, &str)], code_index: bool) -> Result<Vec<String>, String> {
    linked_in(&["src"], name, files, code_index)
}

/// `linked` with these scan roots.
fn linked_in(
    roots: &[&str],
    name: &str,
    files: &[(&str, &str)],
    code_index: bool,
) -> Result<Vec<String>, String> {
    let root: PathBuf =
        std::env::temp_dir().join(format!("archkeel-java-links-{}-{name}", std::process::id()));
    let io = |error: std::io::Error| error.to_string();
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().ok_or("no parent")?).map_err(io)?;
        std::fs::write(path, text).map_err(io)?;
    }
    let request = JavaRequest {
        protocol_version: Version::V18,
        source: SourceInput {
            root: root.to_str().ok_or("temporary path")?.to_owned(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: roots.iter().map(|root| (*root).to_owned()).collect(),
            namespace: "shop".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: JavaSettings { code_index },
    };
    let mut paths: Vec<String> = files.iter().map(|(path, _)| (*path).to_owned()).collect();
    paths.sort();
    let replies = archkeel_java_collector::typed_replies(vec![(request, &[])], paths)
        .map_err(|failure| format!("{failure:?}"))?;
    std::fs::remove_dir_all(&root).map_err(io)?;
    let facts = &replies[0].facts;
    let line = |id: &archkeel_facts::ids::EvidenceId| {
        facts
            .evidence
            .iter()
            .find(|site| &site.id == id)
            .map_or(0, |site| site.line)
    };
    Ok(facts
        .source_call_candidates
        .iter()
        .map(|link| {
            assert_eq!(link.trust, NavigationTrust::Linked);
            // Admission requires the target module to be the file of the declaration.
            let declared = facts
                .evidence
                .iter()
                .find(|site| site.id == link.declaration_evidence)
                .map(|site| site.file.as_str());
            let module = facts
                .files
                .iter()
                .find(|file| file.module.as_str() == link.target_module)
                .map(|file| file.rel_path.as_str());
            assert_eq!(declared, module, "{}", link.target);
            let binding = match &link.binding {
                NavigationBinding::Receiver { .. } => "receiver",
                NavigationBinding::Import { .. } => "import",
                NavigationBinding::WrittenName { .. } => "written",
                _ => "other",
            };
            format!(
                "{} {} -> {} {} {binding}",
                link.expression,
                line(&link.call_evidence),
                link.target,
                line(&link.declaration_evidence)
            )
        })
        .collect())
}

fn links(name: &str, source: &str, code_index: bool) -> Result<Vec<String>, String> {
    linked(name, &[("src/A.java", source)], code_index)
}

#[test]
fn the_written_form_and_the_argument_count_select_one_declaration() -> Result<(), String> {
    let source = "package shop;\n\
        class A {\n\
          A() { this(1); }\n\
          A(int a) {}\n\
          void m() {}\n\
          void m(int a) {}\n\
          void v(int... a) {}\n\
          void c() { m(); m(1); this.m(); v(); v(1, 2); later(); }\n\
          void later() {}\n\
        }\n";
    assert_eq!(
        links("select", source, true)?,
        [
            "this 3 -> shop.A.A.A 4 receiver",
            "m 8 -> shop.A.A.m 5 receiver",
            "m 8 -> shop.A.A.m 6 receiver",
            "this.m 8 -> shop.A.A.m 5 receiver",
            "v 8 -> shop.A.A.v 7 receiver",
            "v 8 -> shop.A.A.v 7 receiver",
            "later 8 -> shop.A.A.later 9 receiver",
        ]
    );
    assert!(links("discovery", source, false)?.is_empty());
    Ok(())
}

#[test]
fn a_call_that_another_declaration_can_take_stays_open() -> Result<(), String> {
    let source = "package shop;\n\
        class A {\n\
          void f(int a) {}\n\
          void f(String s) {}\n\
          boolean equals(A other) { return true; }\n\
          void c() { f(1); equals(null); g(); }\n\
        }\n\
        class B extends java.util.ArrayList<String> {\n\
          void h() {}\n\
          void k() { h(); this.h(); }\n\
        }\n\
        enum E { X; void e() {} void k() { e(); } }\n\
        record R(int a) { R(String s) { this(s.length()); } }\n";
    // `this(...)` of the record calls its canonical constructor, which no written one shows.
    assert!(links("open", source, true)?.is_empty());
    Ok(())
}

#[test]
fn a_nested_type_reaches_the_type_around_it_only_through_a_name_it_does_not_declare(
) -> Result<(), String> {
    let source = "package shop;\n\
        class A {\n\
          void o() {}\n\
          void p() {}\n\
          class I {\n\
            void o(int a) {}\n\
            void i() { o(); p(); this.p(); }\n\
          }\n\
          class J extends A { void j() { p(); } }\n\
          void q() { new Object() { void r() { p(); } }; }\n\
        }\n";
    assert_eq!(
        links("nested", source, true)?,
        [
            "p 7 -> shop.A.A.p 4 receiver",
            "p 9 -> shop.A.A.p 4 written"
        ]
    );
    Ok(())
}

#[test]
fn a_known_supertype_decides_a_call_that_the_own_type_declares() -> Result<(), String> {
    let source = "package shop;\n\
        class A {\n\
          void p() {}\n\
        }\n\
        class B extends A {\n\
          void h() {}\n\
          void k() { h(); this.h(); p(); }\n\
        }\n";
    // `p()` names the written supertype `A` as its witness.
    assert_eq!(
        links("supertype", source, true)?,
        [
            "h 7 -> shop.A.B.h 6 receiver",
            "this.h 7 -> shop.A.B.h 6 receiver",
            "p 7 -> shop.A.A.p 3 written"
        ]
    );
    Ok(())
}

#[test]
fn a_single_type_import_decides_the_type_of_a_static_call_and_a_creation() -> Result<(), String> {
    let t = "package shop.a;\n\
        public class T extends S {\n\
          public T(int x) {}\n\
          static void s(int a) {}\n\
          static void s(String a, int b) {}\n\
        }\n";
    let s = "package shop.a;\npublic class S { static void inherited() {} }\n";
    let u = "package shop.b;\n\
        import shop.a.T;\n\
        class U {\n\
          void u() { T.s(1); new T(2); T.s(\"x\", 1); new T(); T.inherited(); }\n\
          static class N { void n() { T.s(1); } }\n\
        }\n\
        class X { static void x() {} void y() { X.x(); new X(); } }\n\
        class W extends java.util.ArrayList<String> { void w() { T.s(1); } }\n";
    // A variable or a type parameter `T` anywhere in a file can hide the imported type there.
    let v = "package shop.b;\nimport shop.a.T;\nclass V { void v(int T) { T.s(1); } }\n";
    let q = "package shop.b;\nimport shop.a.T;\nclass Q { <T> void q() { T.s(1); } }\n";
    let files = [
        ("src/a/T.java", t),
        ("src/a/S.java", s),
        ("src/b/U.java", u),
        ("src/b/V.java", v),
        ("src/b/Q.java", q),
    ];
    assert_eq!(
        linked("import", &files, true)?,
        [
            "T.s 4 -> shop.a.T.T.s 4 import",
            "T 4 -> shop.a.T.T.T 3 import",
            "T.s 4 -> shop.a.T.T.s 5 import",
            "T.inherited 4 -> shop.a.S.S.inherited 2 import",
            "T.s 5 -> shop.a.T.T.s 4 import",
            "X.x 7 -> shop.b.U.X.x 7 written",
        ]
    );
    Ok(())
}

#[test]
fn a_record_component_declares_a_method_that_no_source_shows() -> Result<(), String> {
    let source = "package shop;\n\
        class A {\n\
          int a() { return 0; }\n\
          record R(int a) {\n\
            int f() { return a(); }\n\
            int g() { return this.a(); }\n\
          }\n\
          record P(int a) {\n\
            int a(int... x) { return 0; }\n\
            int f() { return a(); }\n\
            int g() { return this.a(); }\n\
          }\n\
          int c() { return a(); }\n\
        }\n";
    assert_eq!(
        links("record", source, true)?,
        ["a 13 -> shop.A.A.a 3 receiver"]
    );
    Ok(())
}

#[test]
fn a_static_import_can_hide_an_imported_type() -> Result<(), String> {
    let stock = "package shop.a;\npublic class Stock { public static void run() {} }\n";
    let k = "package shop.a;\npublic class K { public static Stock Stock = null; }\n";
    let single = "package shop.b;\nimport shop.a.Stock;\nimport static shop.a.K.Stock;\n\
        class U { void u() { Stock.run(); } }\n";
    let project = "package shop.b;\nimport shop.a.Stock;\nimport static shop.a.K.*;\n\
        class V { void v() { Stock.run(); } }\n";
    let outside = "package shop.b;\nimport shop.a.Stock;\nimport static java.util.Collections.*;\n\
        class W { void w() { Stock.run(); } }\n";
    let plain = "package shop.b;\nimport shop.a.Stock;\nclass X { void x() { Stock.run(); } }\n";
    let files = [
        ("src/a/Stock.java", stock),
        ("src/a/K.java", k),
        ("src/b/U.java", single),
        ("src/b/V.java", project),
        ("src/b/W.java", outside),
        ("src/b/X.java", plain),
    ];
    assert_eq!(
        linked("static", &files, true)?,
        ["Stock.run 3 -> shop.a.Stock.Stock.run 2 import"]
    );
    Ok(())
}

#[test]
fn a_statically_imported_member_type_can_be_the_supertype() -> Result<(), String> {
    let s = "package shop.q;\npublic class S { public static class T { public void m() {} } }\n";
    let t = "package shop.p;\npublic class T {}\n";
    // javac selects the inherited `S.T.m()`: a fixed arity wins over a variable arity.
    let a = "package shop.p;\nimport static shop.q.S.T;\n\
        class A extends T { void m(int... x) {} void c() { m(); } }\n";
    let b = "package shop.p;\nclass B extends T { void m(int... x) {} void c() { m(); } }\n";
    let files = [
        ("src/q/S.java", s),
        ("src/p/T.java", t),
        ("src/p/A.java", a),
        ("src/p/B.java", b),
    ];
    assert_eq!(
        linked("static-super", &files, true)?,
        ["m 2 -> shop.p.B.B.m 2 receiver"]
    );
    Ok(())
}

#[test]
fn a_file_with_incomplete_names_decides_no_link() -> Result<(), String> {
    let escaped = "package shop;\nclass A { void m(int x) {} void \\u006d(String s) {} void c() { m(\"s\"); } }\n";
    let comment = "package shop;\nclass B { void m(int x) {} // \\u000a void m(String s) {}\n void c() { m(\"s\"); } }\n";
    let annotated = "package shop;\n@interface X {}\n\
        class C { void m(int x) {} void m(final @X String @X ... s) {} void c() { m(\"s\"); } }\n";
    let target = "package shop.t;\npublic class T { public static void s(int x) {} \
        public static void \\u0073(String x) {} }\n";
    let user = "package shop.u;\nimport shop.t.T;\nclass U { void u() { T.s(\"x\"); } }\n";
    let parent = "package shop;\nclass P { void \\u006d(String s) {} }\n";
    let child = "package shop;\nclass Q extends P { void m(int x) {} void c() { m(\"s\"); } }\n";
    let plain = "package shop;\nclass D { void m(int x) {} void c() { m(1); } }\n";
    let files = [
        ("src/A.java", escaped),
        ("src/B.java", comment),
        ("src/C.java", annotated),
        ("src/t/T.java", target),
        ("src/u/U.java", user),
        ("src/P.java", parent),
        ("src/Q.java", child),
        ("src/D.java", plain),
    ];
    assert_eq!(
        linked("incomplete", &files, true)?,
        ["m 2 -> shop.D.D.m 2 receiver"]
    );
    Ok(())
}

#[test]
fn a_comment_in_an_import_keeps_its_simple_name() -> Result<(), String> {
    let q = "package shop.r.q;\npublic class T { public void m() {} }\n";
    let t = "package shop.p;\npublic class T {}\n";
    // javac selects the inherited `q.T.m()`: a fixed arity wins over a variable arity.
    let a = "package shop.p;\nimport shop.r.q./* c */T;\n\
        class A extends T { void m(int... x) {} void c() { m(); } }\n";
    let b = "package shop.p;\nimport shop.r.q. // c\nT;\n\
        class B extends T { void m(int... x) {} void c() { m(); } }\n";
    let c = "package shop.p;\nclass C extends T { void m(int... x) {} void c() { m(); } }\n";
    let files = [
        ("src/r/q/T.java", q),
        ("src/p/T.java", t),
        ("src/p/A.java", a),
        ("src/p/B.java", b),
        ("src/p/C.java", c),
    ];
    assert_eq!(
        linked("import-comment", &files, true)?,
        ["m 2 -> shop.p.C.C.m 2 receiver"]
    );
    Ok(())
}

#[test]
fn the_written_type_of_a_receiver_variable_decides_its_call() -> Result<(), String> {
    let stock = "package shop;\npublic class Stock { public void take() {} \
        public static class Lot { public void take() {} } }\n";
    let order = "package shop;\npublic class Order { public void take() {} }\n";
    let a = "package shop;\n\
        class A<T> {\n\
          Stock field;\n\
          Stock[] lots;\n\
          void hides() { Order field = null; field.take(); }\n\
          void own() { field.take(); }\n\
          void siblings() { { Stock x = null; } { Order x = null; x.take(); } }\n\
          void member(Stock.Lot lot) { lot.take(); }\n\
          void variable(T t, Stock[] many, Stock one[]) { t.take(); many.clone(); one.clone(); }\n\
          void inferred() { var v = new Stock(); v.take(); }\n\
          void lambdas() { java.util.function.Consumer<Stock> c = s -> s.take(); \
            java.util.function.Consumer<Stock> d = (Stock s) -> s.take(); }\n\
          void pattern(Object o) { if (o instanceof Stock p) { p.take(); } }\n\
          class Inner { void inner() { field.take(); } }\n\
        }\n";
    // A record component, a single static import, a comment in an import and an escape.
    let record = "package shop;\nrecord R(Stock s) { void r() { s.take(); } }\n";
    let k =
        "package shop.k;\npublic class K { public static class Stock { public void take() {} } }\n";
    let imported = "package shop;\nimport static shop.k.K.Stock;\n\
        class S { void s(Stock x) { x.take(); } }\n";
    let other = "package shop.o;\npublic class Stock { public void take() {} }\n";
    let commented = "package shop;\nimport shop.o./* c */Stock;\n\
        class C { void c(Stock x) { x.take(); } }\n";
    // An escape in a package closes every type of that package.
    let escaped =
        "package shop.e;\npublic class E { public void take() {} void \\u0074ake() {} }\n";
    let user = "package shop.e;\nclass U { void u(E x) { x.take(); } }\n";
    let files = [
        ("src/A.java", a),
        ("src/Stock.java", stock),
        ("src/Order.java", order),
        ("src/R.java", record),
        ("src/k/K.java", k),
        ("src/S.java", imported),
        ("src/o/Stock.java", other),
        ("src/C.java", commented),
        ("src/e/E.java", escaped),
        ("src/e/U.java", user),
    ];
    assert_eq!(
        linked("variable", &files, true)?,
        [
            "field.take 5 -> shop.Order.Order.take 2 written",
            "field.take 6 -> shop.Stock.Stock.take 2 written",
            "x.take 7 -> shop.Order.Order.take 2 written",
            "lot.take 8 -> shop.Stock.Stock.Lot.take 2 written",
            "s.take 11 -> shop.Stock.Stock.take 2 written",
        ]
    );
    Ok(())
}

#[test]
fn a_subtype_inherits_only_what_the_written_modifiers_pass_on() -> Result<(), String> {
    let s = "package shop.s;\n\
        public class S {\n\
          private void a() {}\n\
          void b() {}\n\
          protected void c() {}\n\
          public void d() {}\n\
        }\n";
    let i = "package shop.s;\npublic interface I { static void e() {} default void f() {} }\n";
    // javac: the private `a` and the static `e` are not members of `A`; the outer type decides.
    let a = "package shop.s;\n\
        class O {\n\
          void a() {}\n\
          void e() {}\n\
          class A extends S implements I { void x() { a(); b(); c(); d(); e(); f(); } }\n\
          class B extends S { void b() {} void x() { b(); } }\n\
        }\n";
    // `b` is package-private in another package: no type of this file inherits it.
    let p = "package shop.p;\nclass P extends shop.s.S { void x() { b(); d(); } }\n";
    let files = [
        ("src/s/S.java", s),
        ("src/s/I.java", i),
        ("src/s/O.java", a),
        ("src/p/P.java", p),
    ];
    assert_eq!(
        linked("modifiers", &files, true)?,
        [
            "a 5 -> shop.s.O.O.a 3 receiver",
            "b 5 -> shop.s.S.S.b 4 written",
            "c 5 -> shop.s.S.S.c 5 written",
            "d 5 -> shop.s.S.S.d 6 written",
            "e 5 -> shop.s.O.O.e 4 receiver",
            "f 5 -> shop.s.I.I.f 2 written",
        ]
    );
    Ok(())
}

#[test]
fn a_single_static_import_decides_a_bare_call_that_no_type_around_it_declares() -> Result<(), String>
{
    let k = "package shop.k;\n\
        public class K {\n\
          public static void run(int a) {}\n\
          public void stop() {}\n\
          public static void twice() {}\n\
        }\n";
    let l = "package shop.k;\npublic class L { public static void twice() {} }\n";
    let a = "package shop;\n\
        import static shop.k.K.run;\n\
        import static shop.k.K.stop;\n\
        class A { void x() { run(1); stop(); } }\n";
    let shadow = "package shop;\nimport static shop.k.K.run;\nclass B { void run(int a) {} void x() { run(1); } }\n";
    let two = "package shop;\nimport static shop.k.K.twice;\nimport static shop.k.L.twice;\n\
        class C { void x() { twice(); } }\n";
    let demand = "package shop;\nimport static shop.k.K.*;\nclass D { void x() { run(1); } }\n";
    let files = [
        ("src/k/K.java", k),
        ("src/k/L.java", l),
        ("src/A.java", a),
        ("src/B.java", shadow),
        ("src/C.java", two),
        ("src/D.java", demand),
    ];
    assert_eq!(
        linked("static-import", &files, true)?,
        [
            "run 4 -> shop.k.K.K.run 3 written",
            "run 3 -> shop.B.B.run 3 receiver",
        ]
    );
    Ok(())
}

#[test]
fn a_package_private_method_behind_another_package_keeps_the_call_open() -> Result<(), String> {
    // `S` in `p` extends `q.E`; `A` and `O.In` in `p` extend `S`. javac selects `S.put(String)`,
    // `S.b()` and `S.run()`; the written names do not prove that `S` passes them on.
    let files = [
        (
            "src/q/E.java",
            "package shop.q;\npublic class E { public void put(Object o) {} public void other() {} }\n",
        ),
        (
            "src/p/S.java",
            "package shop.p;\nimport shop.q.E;\n\
             public class S extends E { void put(String s) {} void b() {} static void run() {} }\n",
        ),
        (
            "src/p/K.java",
            "package shop.p;\npublic class K { public static void run() {} }\n",
        ),
        (
            "src/p/A.java",
            "package shop.p;\nimport static shop.p.K.run;\n\
             class A extends S { void k(A a) { put(\"s\"); a.put(\"s\"); run(); other(); } }\n",
        ),
        (
            "src/p/O.java",
            "package shop.p;\nclass O { void b() {} class In extends S { void x() { b(); } } }\n",
        ),
    ];
    // Only the public method of `E` passes through both packages.
    assert_eq!(
        linked("package-private", &files, true)?,
        ["other 3 -> shop.q.E.E.other 2 written"]
    );
    // A chain `A` (p) -> `M` (q) -> `S2` (p): the package-private `z` stays open too.
    let chain = [
        (
            "src/p/S2.java",
            "package shop.p;\npublic class S2 { void z() {} }\n",
        ),
        (
            "src/q/M.java",
            "package shop.q;\nimport shop.p.S2;\npublic class M extends S2 {}\n",
        ),
        (
            "src/p/A.java",
            "package shop.p;\nimport shop.q.M;\nclass A extends M { void k() { z(); } }\n",
        ),
    ];
    assert_eq!(linked("chain", &chain, true)?, Vec::<String>::new());
    Ok(())
}

#[test]
fn main_code_never_links_to_test_code() -> Result<(), String> {
    // javac compiles `src/main` without `src/test`, so `Stock` is `shop.o.Stock` there.
    let files = [
        (
            "src/main/java/p/A.java",
            "package shop.p;\nimport shop.o.*;\nclass A { Stock s; void k() { s.take(); } }\n",
        ),
        (
            "src/main/java/o/Stock.java",
            "package shop.o;\npublic class Stock { public void take() {} }\n",
        ),
        (
            "src/test/java/p/Stock.java",
            "package shop.p;\nclass Stock { void take() {} void t() { new Stock().take(); } }\n",
        ),
    ];
    let found = linked_in(
        &["src/main/java", "src/test/java"],
        "test-code",
        &files,
        true,
    )?;
    assert!(
        found.iter().all(|link| !link.starts_with("s.take")),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn a_for_variable_and_a_commented_static_import_do_not_decide_a_call() -> Result<(), String> {
    // The second `x` names the field `Order x`, not the for variable (JLS 6.3): it stays open.
    // javac selects the more specific `L.run(String)`; the comment hides the owner `L`.
    let source = "package shop;\n\
        import static shop.K.run;\n\
        import static shop.L./* c */run;\n\
        class A {\n\
          Order x;\n\
          void k() { for (Stock x : x.list()) { x.take(); } run(\"s\"); }\n\
        }\n\
        class Order { java.util.List<Stock> list() { return null; } }\n\
        class Stock { void take() {} }\n";
    let files = [
        ("src/A.java", source),
        (
            "src/K.java",
            "package shop;\npublic class K { public static void run(Object o) {} }\n",
        ),
        (
            "src/L.java",
            "package shop;\npublic class L { public static void run(String s) {} }\n",
        ),
    ];
    assert_eq!(
        linked("for-static", &files, true)?,
        ["x.take 6 -> shop.A.Stock.take 9 written"]
    );
    // Without the commented import, the one static import decides the call.
    let one =
        files.map(|(path, text)| (path, text.replace("import static shop.L./* c */run;", "")));
    let one: Vec<(&str, &str)> = one.iter().map(|(p, t)| (*p, t.as_str())).collect();
    assert!(linked("for-static-one", &one, true)?
        .contains(&"run 6 -> shop.K.K.run 2 written".to_owned()));
    Ok(())
}

#[test]
fn a_type_of_the_package_in_another_source_root_decides_nothing() -> Result<(), String> {
    // javac compiles `A` without the test set, so `Base` is `shop.o.Base` and `m()` is its
    // method. The test `Base` decides nothing, and nothing falls through to the static import.
    let sets = [
        (
            "src/main/java/p/A.java",
            "package shop.p;\nimport shop.o.*;\nimport static shop.p.K.m;\n\
             class A extends Base { void k() { m(); } }\n",
        ),
        (
            "src/main/java/p/K.java",
            "package shop.p;\npublic class K { public static void m() {} }\n",
        ),
        (
            "src/test/java/p/Base.java",
            "package shop.p;\nclass Base {}\n",
        ),
        (
            "src/main/java/o/Base.java",
            "package shop.o;\npublic class Base { public void m() {} }\n",
        ),
        (
            "src/test/java/p/ATest.java",
            "package shop.p;\nclass ATest { K k; void t() { k.m(); } }\n",
        ),
    ];
    let roots = ["src/main/java", "src/test/java"];
    // A test that calls a main type of its package stays open too (AD-4465).
    assert_eq!(
        linked_in(&roots, "sets", &sets, true)?,
        Vec::<String>::new()
    );
    // Two modules that share a package, and a project class named like a JDK class.
    let modules = [
        (
            "m1/src/main/java/p/A.java",
            "package shop.p;\nclass A { Stock s; Thread t; void k() { s.take(); t.start(); } }\n",
        ),
        (
            "m2/src/main/java/p/Stock.java",
            "package shop.p;\npublic class Stock { public void take() {} }\n",
        ),
        (
            "m2/src/main/java/p/Thread.java",
            "package shop.p;\npublic class Thread { public void start() {} }\n",
        ),
    ];
    let roots = ["m1/src/main/java", "m2/src/main/java"];
    assert_eq!(
        linked_in(&roots, "modules", &modules, true)?,
        Vec::<String>::new()
    );
    // In one source root the same package decides the call.
    let one = modules.map(|(path, text)| (path.replace("m2/", "m1/"), text));
    let one: Vec<(&str, &str)> = one.iter().map(|(p, t)| (p.as_str(), *t)).collect();
    assert_eq!(
        linked_in(&["m1/src/main/java"], "one-root", &one, true)?,
        [
            "s.take 2 -> shop.p.Stock.Stock.take 2 written",
            "t.start 2 -> shop.p.Thread.Thread.start 2 written",
        ]
    );
    Ok(())
}

#[test]
fn one_root_that_holds_main_and_test_code_or_two_modules_decides_no_package_type(
) -> Result<(), String> {
    let a = "package shop.p;\nclass A extends Base { Stock s; void k() { m(); s.take(); } }\n";
    let base = "package shop.p;\nclass Base { void m() {} }\n";
    let stock = "package shop.p;\npublic class Stock { public void take() {} }\n";
    // Nested roots give a main file and a test file the same package `shop.p`: the longest root
    // that holds a file is its root, so the test `Base` and the `Stock` of the test root decide
    // nothing for `A`.
    let nested = [
        ("src/p/A.java", a),
        ("src/test/java/p/Base.java", base),
        ("src/test/java/p/Stock.java", stock),
    ];
    for roots in [["src/test/java", "src"], ["src", "src/test/java"]] {
        assert_eq!(
            linked_in(&roots, "nested-roots", &nested, true)?,
            Vec::<String>::new(),
            "{roots:?}"
        );
    }
    // One root `.`: a test set or a second module below it is part of the module name, so it is
    // another package and the lookup does not reach it.
    let below = [
        ("p/A.java", a),
        ("src/test/java/p/Base.java", base),
        ("m2/p/Stock.java", stock),
    ];
    assert_eq!(
        linked_in(&["."], "below", &below, true)?,
        Vec::<String>::new()
    );
    // Control: in one root the same files link.
    let one = [
        ("src/p/A.java", a),
        ("src/p/Base.java", base),
        ("src/p/Stock.java", stock),
    ];
    assert_eq!(
        linked_in(&["src"], "control", &one, true)?,
        [
            "m 2 -> shop.p.Base.Base.m 2 written",
            "s.take 2 -> shop.p.Stock.Stock.take 2 written",
        ]
    );
    Ok(())
}
