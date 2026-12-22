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
