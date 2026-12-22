//! The written callers of one name.

use archkeel_java_collector::written_callers;

fn at(line: i64, function: &str) -> (i64, String) {
    (line, function.to_owned())
}

#[test]
fn invocations_and_creations_are_found_with_their_method() {
    let source = r#"class A {
  int x = wanted();
  A() { new wanted(); }
  void run(A a) {
    a.b().wanted(1);
    new p.q.wanted<String>() { void go() { wanted(); } };
    list.forEach(i -> wanted(i));
  }
}
"#;
    assert_eq!(
        written_callers(source, "wanted").unwrap(),
        (
            vec![
                at(2, "<module>"),
                at(3, "A"),
                at(5, "run"),
                at(6, "run"),
                at(6, "go"),
                at(7, "run"),
            ],
            false
        )
    );
}

#[test]
fn a_name_that_is_not_called_is_no_hit() {
    let source = "class A { void wanted() { r = A::wanted; s = \"wanted()\"; /* wanted() */ \
                  x = wanted + other.wanted; this.go(wanted); } }";
    assert_eq!(
        written_callers(source, "wanted").unwrap(),
        (Vec::new(), false)
    );
}

#[test]
fn a_broken_file_is_partial() {
    let source = "class A { void run() { wanted(); } void ( { }";
    let (found, partial) = written_callers(source, "wanted").unwrap();
    assert_eq!(found, [at(1, "run")]);
    assert!(partial);
}

#[test]
fn the_line_is_the_line_of_the_name() {
    let source = "class A { void run() {\n  builder\n    .a()\n    .wanted()\n    .b();\n  \
                  x = new p.q\n    .wanted<\n      A>();\n  wanted\n    (1);\n} }\n";
    assert_eq!(
        written_callers(source, "wanted").unwrap(),
        (vec![at(4, "run"), at(7, "run"), at(9, "run")], false)
    );
}
