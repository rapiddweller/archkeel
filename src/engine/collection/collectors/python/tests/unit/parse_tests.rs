// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use ruff_python_ast::Stmt;

#[test]
fn comments_include_fstring_expression_comments_but_not_strings() {
    let text = "x = f\"€{1 # type: ignore[x]\n}\"\ny = '# type: ignore[y]'  # type: int\r\n";
    let module =
        crate::module::Module::new("x.py".into(), "x".into(), text.into(), parse(text).unwrap());
    let found: Vec<&str> = module
        .comments
        .into_iter()
        .map(|range| &text[range])
        .collect();
    assert_eq!(found, ["# type: ignore[x]", "# type: int"]);
}

#[test]
fn newer_syntax_keeps_the_written_import() {
    let module = parse("type Alias = int\nfrom app import other\nvalue = t'{other}'\n").unwrap();
    assert!(matches!(
        module.syntax().body.as_slice(),
        [Stmt::TypeAlias(_), Stmt::ImportFrom(_), Stmt::Assign(_)]
    ));
}

#[test]
fn a_ruff_error_keeps_its_line_and_reason() {
    let text = "import app.other\n    import app.invalid\n";
    let failure = parse(text).unwrap_err();
    let options = ParseOptions::from(Mode::Module).with_target_version(PythonVersion::latest());
    let ruff_error = ruff_python_parser::parse(text, options).unwrap_err();
    assert_eq!(failure.exception, ExceptionName::IndentationError);
    assert_eq!(failure.line, 2);
    assert_eq!(failure.message, ruff_error.error.to_string());
}

#[test]
fn nested_calls_and_blocks_still_parse() {
    let calls = format!(
        "x = {}a{}\n",
        "f(g(a, [b, {c: (d,)}], k=".repeat(20),
        "))".repeat(20)
    );
    assert!(parse(&calls).is_ok());
    let blocks: String = (0..60)
        .map(|level| format!("{}if not a or b < c:\n", " ".repeat(level)))
        .collect();
    assert!(parse(&format!("{blocks}{}pass\n", " ".repeat(60))).is_ok());
}
