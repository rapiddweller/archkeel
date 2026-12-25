// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::survey::targets::tests::survey_of;
use archkeel_source::test_tree::Tree;

/// The calls that link to `Box.run`, one through `self` and one through a typed parameter.
fn links(members: &str) -> Vec<String> {
    let text = format!(
        "class Box:\n    def run(self): pass\n    def use(self): self.run()\n{members}\ndef other(x: Box): x.run()\n"
    );
    let tree = Tree::new(&[("src/pkg/api.py", text.as_str())]);
    let mut found: Vec<_> = survey_of(&tree, &["src"], "pkg", true)
        .source_call_candidates
        .into_iter()
        .filter(|candidate| candidate.target == "pkg.api.Box.run")
        .map(|candidate| candidate.expression)
        .collect();
    found.sort_unstable();
    found
}

#[test]
fn a_class_that_does_not_replace_the_name_links_both_call_forms() {
    for members in [
        "",
        "    def __new__(cls): return object.__new__(cls)\n",
        "    def __init_subclass__(cls): pass\n",
        "    def __getattr__(self, name): return name\n",
        "    def __setattr__(self, name, value): pass\n",
        "    def __setstate__(self, state):\n        for k, v in state.items(): setattr(self, k, v)\n",
        "    def __init__(self, state):\n        for k, v in state.items(): setattr(self, k, v)\n",
        "    def __init__(self, other): other.run = self\n",
        "    def __init__(self): self.walk = 1\n",
    ] {
        assert_eq!(links(members), ["self.run", "x.run"], "{members}");
    }
}

#[test]
fn a_written_replacement_leaves_both_call_forms_open() {
    for members in [
        "    def __init__(self, other): self.run = other\n",
        "    def __init__(this, other): this.run = other\n",
        "    def __init__(self, other): self.run, self.x = other\n",
        "    def __init__(self, other):\n        def late(): self.run = other\n",
        "    def __init__(self, other): setattr(self, \"run\", other)\n",
        "    def swap(self, other): Box.run = other\n",
        "    @classmethod\n    def swap(cls, other): cls.run = other\n",
        "    def swap(self, other): self.__class__ = other\n",
        "    def __getattribute__(self, name): return print\n",
        "    __class__ = property(print)\n",
        "    run = print\n",
    ] {
        assert!(links(members).is_empty(), "{members}");
    }
}

#[test]
fn a_self_call_needs_the_receiver_of_its_own_method() {
    let tree = Tree::new(&[(
        "src/pkg/ui.py",
        "class View:
    def draw(self): pass
    def run(this):
        this.draw()
        def inner(this): this.draw()
        return lambda this: this.draw()
    def replaced(self):
        self = another()
        self.draw()
    @staticmethod
    def utility(self): self.draw()
    def dead(self):
        return
        self.draw()
",
    )]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let links: Vec<_> = found
        .source_call_candidates
        .iter()
        .map(|candidate| (candidate.expression.as_str(), candidate.target.as_str()))
        .collect();
    assert_eq!(links, [("this.draw", "pkg.ui.View.draw")]);
}

/// The calls that link to the nested class `Box.Inner`, through the object and through the class.
fn nested_links(inner: &str, members: &str) -> Vec<String> {
    let text = format!(
        "class Box:\n    class Inner: {inner}\n    def use(self):\n        self.Inner()\n        \
         def late(): self.Inner()\n    def own(self): Box.Inner(); type(self).Inner(); \
         self.__class__.Inner()\n    @classmethod\n    def make(cls): cls.Inner()\n    \
         def __init_subclass__(cls): cls.Inner()\n{members}\n"
    );
    let tree = Tree::new(&[("src/pkg/api.py", text.as_str())]);
    let mut found: Vec<_> = survey_of(&tree, &["src"], "pkg", true)
        .source_call_candidates
        .into_iter()
        .filter(|candidate| candidate.target == "pkg.api.Box.Inner")
        .map(|candidate| candidate.expression)
        .collect();
    found.sort_unstable();
    found
}

#[test]
fn an_object_that_replaces_a_nested_class_leaves_only_its_own_calls_open() {
    for inner in ["pass", "\n        def __init__(self): pass"] {
        let every = nested_links(inner, "    def __setattr__(self, name, value): pass");
        assert_eq!(every.iter().filter(|call| *call == "self.Inner").count(), 2);
        assert_eq!(every.len(), 7, "{every:?}");
        for members in [
            "    def __init__(self, other): self.Inner = other",
            "    def __init__(self, other): setattr(self, \"Inner\", other)",
            "    def swap(self, other): Box.Inner = other",
            "    def __getattribute__(self, name): return print",
        ] {
            let left = nested_links(inner, members);
            assert!(!left.contains(&"self.Inner".to_owned()), "{members}");
            assert_eq!(left.len(), 5, "{members}: {left:?}");
        }
    }
}
