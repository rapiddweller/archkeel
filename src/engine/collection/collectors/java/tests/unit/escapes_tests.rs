// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::first_uncertain;

/// The text from the first uncertain character to the end, or None.
fn uncertain(source: &str) -> Option<&str> {
    let tree = crate::parse(source).unwrap();
    first_uncertain(&tree, source).map(|at| &source[at..])
}

#[test]
fn an_escape_that_cannot_end_its_token_keeps_the_file_certain() {
    for source in [
        r#"class A { String s = "caf\u00e9"; }"#,
        r#"class A { char c = '\u00e9'; }"#,
        r"class A {} // caf\u00e9",
        r"class A {} /* \u0041 \u0022 */",
        r#"class A { String s = "\\u0022"; }"#,
        r#"class A { String s = "\u0027"; }"#,
        "// comment\r\nclass A {}",
        "class A {}\rclass B {}",
        "/* a\rb */ class A {}",
    ] {
        assert_eq!(uncertain(source), None, "{source}");
    }
}

#[test]
fn an_escape_that_can_end_or_change_its_token_is_uncertain() {
    for (source, rest) in [
        (r"// \u000a import a.B;", r"\u000a import a.B;"),
        (r"// \u000d import a.B;", r"\u000d import a.B;"),
        ("// a\rimport a.B;", "\rimport a.B;"),
        (r"/* \u002a/ import a.B; */", r"\u002a/ import a.B; */"),
        (r"/* *\u002f import a.B; */", r"\u002f import a.B; */"),
        (r#"class A { String s = "\u0022; }"#, r#"\u0022; }"#),
        (r#"class A { String s = "\u005c"; }"#, r#"\u005c"; }"#),
        (r#"class A { String s = "\uuu0022"; }"#, r#"\uuu0022"; }"#),
        (r#"class A { String s = "\\\u0022"; }"#, r#"\u0022"; }"#),
        (r"class A { char c = '\u0027'; }", r"\u0027'; }"),
        (r"class \u0041 {}", r"\u0041 {}"),
        (r#"class A { String s = "\u00g1"; }"#, r#"\u00g1"; }"#),
        (r#"class A { String s = "\u00e9"; } // \u000a"#, r"\u000a"),
        // An escaped backslash makes the next written backslash pair start a live escape.
        (
            r"// \u005c\\u000a import a.B;",
            r"\u005c\\u000a import a.B;",
        ),
        (
            r"/* \u005c\\u002a/ import a.B; /* */",
            r"\u005c\\u002a/ import a.B; /* */",
        ),
    ] {
        assert_eq!(uncertain(source), Some(rest), "{source}");
    }
}
