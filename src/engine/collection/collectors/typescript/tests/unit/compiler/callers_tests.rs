// The written callers of one name.

use super::written;

#[test]
fn calls_and_renamed_imports_are_found_with_their_function() {
    let text = r#"import { wanted as find } from "./a";
find();
export function run(a: any) {
  a?.wanted();
  return new wanted(), wanted`x`, (a.b.wanted!)();
}
const later = () => wanted();
class C { constructor() { wanted(); } go() { [1].map(() => wanted()); } }
"#;
    let at = |line, function: &str| (line, function.to_owned());
    assert_eq!(
        written("src/x.ts", text, "wanted").unwrap(),
        (
            vec![
                at(2, "<module>"),
                at(4, "run"),
                at(5, "run"),
                at(5, "run"),
                at(5, "run"),
                at(7, "later"),
                at(8, "constructor"),
                at(8, "go"),
            ],
            false
        )
    );
}

#[test]
fn a_renamed_import_matches_no_property_and_an_export_binds_no_name() {
    let text = "import { wanted as find } from './a';\nlist.find(x);\n\
                export { wanted as other } from './a';\nother();\n";
    assert_eq!(
        written("x.ts", text, "wanted").unwrap(),
        (Vec::new(), false)
    );
}

#[test]
fn a_name_that_is_not_called_is_no_hit() {
    let text = "import { wanted } from './a';\nfunction wanted2() {}\nconst x = wanted;\n\
                run(wanted, 'wanted()'); // wanted()\nconst { [k]: y } = o;\nclass C { [k]() {} }\n";
    assert_eq!(
        written("x.ts", text, "wanted").unwrap(),
        (Vec::new(), false)
    );
}

#[test]
fn the_suffix_selects_jsx_and_a_broken_file_is_partial() {
    let calls = |path, text| written(path, text, "wanted").unwrap();
    assert_eq!(
        calls("x.tsx", "const a = <p>{wanted()}</p>;\n"),
        (vec![(1, "<module>".to_owned())], false)
    );
    let (found, partial) = calls("x.ts", "wanted();\nfunction ( {\n");
    assert_eq!(found, [(1, "<module>".to_owned())]);
    assert!(partial);
}

#[test]
fn the_line_is_the_line_of_the_name() {
    let text = "builder\n  .a()\n  .wanted()\n  .b();\nnew ns\n  .wanted();\nns\n  \
                .wanted`x`;\nx\n  ?.wanted!(1);\n(y\n  .wanted)(2);\n";
    let (found, partial) = written("x.ts", text, "wanted").unwrap();
    let lines: Vec<_> = found.iter().map(|(line, _)| *line).collect();
    assert_eq!((lines, partial), (vec![3, 6, 8, 10, 12], false));
}
