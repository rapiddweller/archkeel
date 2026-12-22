//! The written callers of one name.

use archkeel_kotlin_collector::written_callers;

fn at(line: i64, function: &str) -> (i64, String) {
    (line, function.to_owned())
}

#[test]
fn calls_and_renamed_imports_are_found_with_their_function() {
    let source = r#"import a.b.wanted as find
val x = find()
fun run(a: A) {
    a?.b.wanted<Int>(1, 2)
    wanted { it }
    wanted(1)(2)
    a wanted x
    list.map { p.wanted() }
}
class C : wanted() {
    fun go() = wanted()
}
"#;
    assert_eq!(
        written_callers(source, "wanted").unwrap(),
        (
            vec![
                at(2, "<module>"),
                at(4, "run"),
                at(5, "run"),
                at(6, "run"),
                at(7, "run"),
                at(8, "run"),
                at(10, "<module>"),
                at(11, "go"),
            ],
            false
        )
    );
}

#[test]
fn a_name_that_is_not_called_is_no_hit() {
    let source = "import a.wanted\nfun wanted() { val r = ::wanted; val s = \"wanted()\" \
                  /* wanted() */\n go(wanted, wanted + other.wanted) }\n";
    assert_eq!(
        written_callers(source, "wanted").unwrap(),
        (Vec::new(), false)
    );
}

#[test]
fn a_broken_file_is_partial() {
    let source = "fun run() { wanted() }\nfun ( {\n";
    let (found, partial) = written_callers(source, "wanted").unwrap();
    assert_eq!(found, [at(1, "run")]);
    assert!(partial);
}

#[test]
fn the_line_is_the_line_of_the_name() {
    let source = "fun run() {\n    builder\n        .a()\n        .wanted()\n        .b()\n    \
                  x\n        ?.wanted<A, B>(1)\n    y\n        .z.wanted { it }\n    (a +\n        \
                  b) wanted c\n}\n";
    assert_eq!(
        written_callers(source, "wanted").unwrap(),
        (
            vec![at(4, "run"), at(7, "run"), at(9, "run"), at(11, "run")],
            false
        )
    );
}

#[test]
fn a_unary_operator_hides_no_call() {
    let source = "fun run() {\n    !wanted()\n    -wanted()\n    +wanted()\n    !wanted { }\n    return !wanted()\n    a ?: !wanted()\n    !!wanted()\n    !wanted<T>()\n    go(!wanted(), -wanted())\n    val x = !wanted()\n    x && !wanted()\n    !wanted().ok\n    !a.wanted()\n    !this.wanted()\n    !(wanted())\n}\n";
    let (found, partial) = written_callers(source, "wanted").unwrap();
    let lines: Vec<_> = found.iter().map(|(line, _)| *line).collect();
    assert_eq!(
        (lines, partial),
        (
            vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 10, 11, 12, 13, 14, 15, 16],
            false
        )
    );
}
