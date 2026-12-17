// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::deferred_as;

// The expected values come from `re.search(r"\bdeferred\s+as\b", text)`.
#[test]
fn deferred_as_needs_two_whole_words() {
    assert!(deferred_as("'a.dart' deferred as a"));
    assert!(deferred_as("'a.dart' deferred\n  as a"));
    assert!(!deferred_as("'a.dart' deferredas a"));
    assert!(!deferred_as("'a.dart' xdeferred as a"));
    assert!(!deferred_as("'a.dart' deferred asx"));
    assert!(deferred_as("'a' xdeferred as y deferred as z"));
}
