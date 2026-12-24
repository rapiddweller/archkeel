// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The source-set positions of the Maven and Gradle layout that decide the scope of a file.

/// The test directories of `path`, each as the number of its leading path parts: a part `test`
/// or `tests`, and the set directory of the test set position `src/<set>/<java|kotlin>/` with
/// the set `test` or `<x>Test`. A package or class directory that ends in `Test` is no test set:
/// only the directory right under `src` names the set.
fn test_dirs<'a>(parts: &'a [&'a str]) -> impl Iterator<Item = usize> + 'a {
    parts.iter().enumerate().filter_map(|(at, part)| {
        if matches!(*part, "test" | "tests") {
            return Some(at + 1);
        }
        test_set(parts.get(at..at + 3)?).then_some(at + 2)
    })
}

fn test_set(window: &[&str]) -> bool {
    let set = window[1];
    window[0] == "src"
        && (set == "test" || (set.len() > "Test".len() && set.ends_with("Test")))
        && matches!(window[2], "java" | "kotlin")
}

/// A test source: the file lies in a test directory.
pub(crate) fn is_test_source(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let mut dirs = test_dirs(&parts);
    dirs.next().is_some()
}

/// A test source that `root` does not name: one of its test directories lies below the root.
/// A root at or inside the test directory names it, so a production scan checks its files.
pub(crate) fn is_unnamed_test_source(path: &str, root: &str) -> bool {
    let depth = if root == "." {
        0
    } else {
        root.split('/').count()
    };
    let parts: Vec<&str> = path.split('/').collect();
    let mut dirs = test_dirs(&parts);
    dirs.any(|end| end > depth)
}

/// A file of a test set, `src/test/<java|kotlin>/` or `src/<x>Test/<java|kotlin>/`: a production
/// scan that does not read it states it.
pub(crate) fn is_test_set_source(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts.windows(3).any(test_set)
}

/// The multi-release directory `src/<set>/java<N>/` of a file beside a scanned
/// `src/<set>/java` root. The scan does not read it: it repeats classes of the root on purpose.
pub(crate) fn is_release_source(path: &str, roots: &[String]) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts.windows(3).enumerate().any(|(at, window)| {
        let release = window[2]
            .strip_prefix("java")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if window[0] != "src" || !release {
            return false;
        }
        let set_dir = [&parts[..at + 2], &["java"]].concat().join("/");
        roots.iter().any(|root| {
            root == &set_dir
                || root
                    .strip_prefix(set_dir.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_set_is_named_by_its_position_under_src() {
        assert!(is_test_source("src/test/java/org/A.java"));
        assert!(is_test_source("lib/src/jvmTest/kotlin/org/A.kt"));
        assert!(is_test_source("lib/src/jvmTest/java/org/A.java"));
        // A production package or class directory that ends in Test stays production.
        assert!(!is_test_source("src/main/java/org/LoadTest/A.java"));
        assert!(!is_test_source("src/main/kotlin/org/jvmTest/kotlin/A.kt"));
        assert!(!is_test_source("src/jvmTest/resources/A.java"));
        assert!(!is_test_source("src/Test/java/A.java"));
        assert!(!is_test_source("src/latest/java/A.java"));
        assert!(!is_test_source("src/contest/java/A.java"));
        assert!(!is_test_source("lib/fooTest/java/A.java"));
    }

    #[test]
    fn a_root_at_or_inside_a_test_directory_names_it() {
        let file = "m/src/jvmTest/java/shop/A.java";
        for root in [
            "m/src/jvmTest",
            "m/src/jvmTest/java",
            "m/src/jvmTest/java/shop",
        ] {
            assert!(!is_unnamed_test_source(file, root), "{root}");
        }
        for root in [".", "m", "m/src"] {
            assert!(is_unnamed_test_source(file, root), "{root}");
        }
        // A project below `tests/`: the root lies in that directory, so it names it.
        let below = "tests/demo/src/main/java/shop/A.java";
        assert!(!is_unnamed_test_source(
            below,
            "tests/demo/src/main/java/shop"
        ));
        assert!(is_unnamed_test_source(
            "tests/demo/src/test/java/shop/ATest.java",
            "tests/demo/src"
        ));
        assert!(is_test_set_source("it/src/test/kotlin/shop/A.kt"));
        assert!(!is_test_set_source("fixtures/test/A.java"));
        assert!(!is_test_set_source("src/main/java/shop/fooTest/A.java"));
    }

    #[test]
    fn a_release_directory_beside_a_scanned_java_root_is_named() {
        let roots = ["m/src/main/java/org/shop".to_owned()];
        assert!(is_release_source(
            "m/src/main/java11/org/shop/A.java",
            &roots
        ));
        assert!(is_release_source(
            "m/src/main/java9/module-info.java",
            &roots
        ));
        assert!(!is_release_source(
            "m/src/main/java/org/shop/A.java",
            &roots
        ));
        assert!(!is_release_source("m/src/main/javax/A.java", &roots));
        assert!(!is_release_source("other/src/main/java11/A.java", &roots));
    }
}
