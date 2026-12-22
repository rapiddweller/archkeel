// The written callers of one name.

use super::written;

#[test]
fn calls_and_aliases_are_found_with_their_function() {
    let text = "from a import wanted as find\nimport b\n\nfind()\n\ndef run():\n    x = b.wanted() or wanted(\n        1)\n    return [find() for _ in x]\n";
    let inside = |line| (line, "run".to_owned());
    assert_eq!(
        written(text, "wanted").unwrap(),
        [(4, "<module>".to_owned()), inside(7), inside(7), inside(9)]
    );
}

#[test]
fn a_name_that_is_not_called_is_no_hit() {
    let text = "from a import wanted\ndef wanted():\n    patch(b, 'wanted', wanted)\n    'wanted()'  # wanted()\n";
    assert_eq!(written(text, "wanted").unwrap(), []);
}

#[test]
fn a_byte_order_mark_is_no_syntax_error() {
    assert_eq!(written("\u{feff}wanted()\n", "wanted").unwrap().len(), 1);
}

#[test]
fn a_file_without_a_tree_is_an_error() {
    assert!(written("def (:\n", "wanted").is_err());
}

#[test]
fn the_line_is_the_line_of_the_name() {
    let text = "(builder\n    .a()\n    .wanted()\n    .b())\nx = builder.a(\n).wanted()\n\
                wanted(\n)\n(y.\n    wanted)()\n";
    let lines: Vec<_> = written(text, "wanted")
        .unwrap()
        .iter()
        .map(|(line, _)| *line)
        .collect();
    assert_eq!(lines, [3, 6, 7, 10]);
}
