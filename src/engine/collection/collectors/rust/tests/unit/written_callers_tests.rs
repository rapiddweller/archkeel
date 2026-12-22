// The written callers of one name, with macro arguments.

use super::written;

#[test]
fn a_call_in_macro_arguments_is_found_with_its_function() {
    let text = r#"fn checks() {
    assert_eq!(wanted(1), 2);
    let list = vec![wanted(2); 3];
    assert!(list.iter().all(|x| format!("{}", a::wanted(x)).is_empty()), "why");
}
"#;
    let (calls, open) = written(text, "wanted").unwrap();
    let inside = |line| (line, "checks".to_owned());
    assert_eq!(calls, [inside(2), inside(3), inside(4)]);
    assert_eq!(open, Vec::<i64>::new());
}

#[test]
fn a_renamed_use_is_followed_for_a_bare_call_only() {
    let text = "use a::wanted as find;\nfn run(x: X) { find(); x.find(); other::find(); }\n";
    let (calls, _) = written(text, "wanted").unwrap();
    assert_eq!(calls, [(2, "run".to_owned())]);
}

#[test]
fn text_that_never_runs_is_no_call() {
    let text = r#"fn quiet() {
    stringify!(wanted(1));
    cfg!(wanted(x));
    println!("wanted()"); // wanted()
}
"#;
    assert_eq!(written(text, "wanted").unwrap(), (Vec::new(), Vec::new()));
}

#[test]
fn a_macro_that_is_not_read_stays_open() {
    let text = r#"macro_rules! call { () => { wanted(1) }; }
fn run() {
    table!(key => wanted(2));
    table!(key => value);
}
"#;
    let (calls, open) = written(text, "wanted").unwrap();
    assert!(calls.is_empty());
    assert_eq!(open, vec![1, 3]);
}

#[test]
fn the_scan_still_reads_no_macro_arguments() {
    let text = "fn run() { assert!(wanted(1)); }";
    let scanned = crate::scan::written_calls(text, &[text], false, true).unwrap();
    let written: Vec<_> = scanned
        .iter()
        .map(|call| call.expression.as_str())
        .collect();
    assert_eq!(written, ["assert!"]);
}

#[test]
fn a_callee_with_generics_or_a_qualified_path_is_found() {
    let text = "fn run() {\n    from_str::<Value>(s);\n    Vec::<u8>::new();\n    \
                ::std::mem::take(x);\n    <Vec<u8>>::new();\n    <T as Default>::default();\n}\n";
    for (name, lines) in [
        ("from_str", vec![2]),
        ("new", vec![3, 5]),
        ("take", vec![4]),
        ("default", vec![6]),
    ] {
        let (found, _) = written(text, name).unwrap();
        let found: Vec<_> = found.iter().map(|(line, _)| *line).collect();
        assert_eq!(found, lines, "{name}");
    }
}

#[test]
fn a_qualified_path_does_not_use_the_name_of_a_use() {
    let text = "use a::wanted as other;\nfn run() {\n    ::other();\n    other::<u8>();\n}\n";
    let (found, _) = written(text, "wanted").unwrap();
    assert_eq!(found, [(4, "run".to_owned())]);
}

#[test]
fn the_line_is_the_line_of_the_name() {
    let text = "fn run() {\n    builder\n        .a()\n        .wanted()\n        .b();\n    \
                module::\n        wanted();\n    wanted::<\n        u8,\n    >();\n    \
                assert!(x\n        .wanted());\n}\n";
    let (found, _) = written(text, "wanted").unwrap();
    let mut lines: Vec<_> = found.iter().map(|(line, _)| *line).collect();
    lines.sort_unstable();
    assert_eq!(lines, [4, 7, 8, 12]);
}
