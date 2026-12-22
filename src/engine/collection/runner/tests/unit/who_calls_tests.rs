// The written callers of one name in a work tree, with counter-examples.

use std::path::Path;

use super::{answer, ITEMS};

const LIMIT: usize = 16_000;

fn tree(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = folder.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let started = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(folder.path())
        .status()
        .unwrap();
    assert!(started.success());
    folder
}

fn asked(folder: &Path, name: &str) -> serde_json::Value {
    // The core takes a canonical root only.
    let folder = folder.canonicalize().unwrap();
    let found = answer(folder.to_str().unwrap(), name.to_owned(), LIMIT).unwrap();
    serde_json::to_value(found).unwrap()
}

fn places(found: &serde_json::Value) -> Vec<(&str, i64)> {
    found["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["file"].as_str().unwrap(),
                item["line"].as_i64().unwrap(),
            )
        })
        .collect()
}

fn unread(found: &serde_json::Value) -> Vec<&str> {
    found["unread_files"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["file"].as_str().unwrap())
        .collect()
}

#[test]
fn every_language_answers_and_ignored_folders_are_not_read() {
    let folder = tree(&[
        ("a.py", b"def run():\n    wanted()\n"),
        ("b.py", b"other.wanted()\n"),
        ("c.rs", b"fn run(x: X) { x.wanted(); assert!(wanted()); }\n"),
        ("d.tsx", b"const a = wanted();\n"),
        ("e.java", b"class E { void run() { wanted(); } }\n"),
        ("f.kt", b"fun run() = wanted()\n"),
        (".gitignore", b"target/\n"),
        ("target/g.py", b"wanted()\n"),
        ("notes.md", b"wanted()\n"),
    ]);
    let found = asked(folder.path(), "wanted");
    assert_eq!(
        places(&found),
        [
            ("a.py", 2),
            ("b.py", 1),
            ("c.rs", 1),
            ("c.rs", 1),
            ("d.tsx", 1),
            ("e.java", 1),
            ("f.kt", 1)
        ]
    );
    assert_eq!(found["total"], 7);
    assert_eq!(found["truncated"], false);
    assert_eq!(
        found["searched"],
        serde_json::json!(
            {"java": 1, "kotlin": 1, "python": 2, "rust": 1, "typescript": 1}
        )
    );
    assert_eq!(found["unsupported"], serde_json::json!({}));
    assert_eq!(
        found["skipped"]["items"],
        serde_json::json!([
            {"suffix": "(none)", "files": 1},
            {"suffix": "md", "files": 1}
        ])
    );
}

#[test]
fn zero_items_name_what_stays_open() {
    let folder = tree(&[
        ("broken.py", b"def wanted(:\n"),
        ("broken.rs", b"fn wanted( {"),
        ("broken.ts", b"wanted; function ( {"),
        ("Broken.java", b"class B { void wanted( }"),
        ("broken.kt", b"fun wanted( {"),
        ("bytes.py", b"\xff"),
        ("web.dart", b"void main() { wanted(); }\n"),
        ("m.rs", b"fn run() { table!(key => wanted(1)); }\n"),
    ]);
    let found = asked(folder.path(), "wanted");
    assert_eq!(found["total"], 0);
    assert!(found["notice"].as_str().unwrap().contains("do not prove"));
    assert_eq!(
        unread(&found),
        [
            "Broken.java",
            "broken.kt",
            "broken.py",
            "broken.rs",
            "broken.ts",
            "bytes.py"
        ]
    );
    assert_eq!(found["unsupported"], serde_json::json!({"dart": 1}));
    assert_eq!(
        found["unread_macros_naming_it"]["items"],
        serde_json::json!([{"file": "m.rs", "line": 1}])
    );
}

#[test]
fn a_large_answer_states_the_total_and_the_truncation() {
    let text = "wanted()\n".repeat(ITEMS + 1);
    let folder = tree(&[("a.py", text.as_bytes())]);
    let found = asked(folder.path(), "wanted");
    assert_eq!(found["total"], ITEMS + 1);
    assert_eq!(found["items"].as_array().unwrap().len(), ITEMS);
    assert_eq!(found["truncated"], true);
}

#[test]
fn only_a_bare_name_is_a_request() {
    let folder = tree(&[]);
    let root = folder.path().canonicalize().unwrap();
    let long = "a".repeat(300);
    for name in ["", "a.wanted", "a::wanted", "wanted()", "1x", &long] {
        let refused = answer(root.to_str().unwrap(), name.to_owned(), LIMIT).err();
        assert!(refused.unwrap().to_string().contains("bare function name"));
    }
}

#[test]
fn the_byte_limit_cuts_rows_and_keeps_the_total() {
    // Each character of the path is longer for Python than in the file system.
    let name = format!("{}.py", "é".repeat(100));
    let text = "wanted()\n".repeat(ITEMS);
    let folder = tree(&[(&name, text.as_bytes())]);
    let found = asked(folder.path(), "wanted");
    assert_eq!(found["total"], ITEMS);
    assert_eq!(found["truncated"], true);
    let shown = found["items"].as_array().unwrap().len();
    // Python writes six bytes for each `é`.
    assert!(shown > 0 && shown * 600 < LIMIT, "{shown}");
}
