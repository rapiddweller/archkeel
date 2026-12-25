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
        "    def __init__(self): self.walk = 1\n",
        "    KINDS = {\"run\": 1}\n    def kind(self, row): return row[\"run\"], getattr(self, \"run\")\n",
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
        "    @staticmethod\n    def swap(other): Box.run = other\n",
        "    def __init__(self, other): other.run = self\n",
        "    def swap(self, other): self.__dict__[\"run\"] = other\n",
        "    def swap(self, other): vars(self)[\"run\"] = other\n",
        "    def swap(self, other): object.__setattr__(self, \"run\", other)\n",
        "    def swap(self, other): type(self).run = other\n",
        "    def swap(self, other):\n        me = self\n        me.run = other\n",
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
        "class Box:
    class Inner: {inner}
    def use(self): self.Inner()
    def own(self): Box.Inner(); type(self).Inner(); self.__class__.Inner()
    @classmethod
    def make(cls): cls.Inner()
    def __init_subclass__(cls): cls.Inner()
{members}
"
    );
    let tree = Tree::new(&[("src/pkg/api.py", text.as_str())]);
    let found = survey_of(&tree, &["src"], "pkg", true).source_call_candidates;
    let links = found
        .into_iter()
        .filter(|c| c.target == "pkg.api.Box.Inner");
    links.map(|candidate| candidate.expression).collect()
}

#[test]
fn an_object_that_replaces_a_nested_class_leaves_only_its_own_calls_open() {
    let own = "self.Inner".to_owned();
    for inner in ["pass", "\n        def __init__(self): pass"] {
        let every = nested_links(inner, "    def __setattr__(self, name, value): pass");
        assert!(every.contains(&own) && every.len() == 6, "{every:?}");
        for members in [
            "    def __init__(self, other): self.Inner = other",
            "    def __init__(self, other): setattr(self, \"Inner\", other)",
            "    def swap(self, other): Box.Inner = other",
            "    def __getattribute__(self, name): return print",
        ] {
            let left = nested_links(inner, members);
            assert!(
                !left.contains(&own) && left.len() == 5,
                "{members}: {left:?}"
            );
        }
    }
}

/// Each call that links, for calls on the own object or class.
fn own_links(text: &str) -> Vec<String> {
    let tree = Tree::new(&[("src/pkg/api.py", text)]);
    let found = survey_of(&tree, &["src"], "pkg", true).source_call_candidates;
    let links = found.into_iter().map(|link| {
        let target = link.target.trim_start_matches("pkg.api.");
        format!("{} -> {target}", link.expression)
    });
    links.collect()
}

#[test]
fn a_call_links_in_a_branch_that_the_analyzer_holds_for_dead() {
    let links = own_links(
        "class Box:
    def run(self): pass
    def use(self):
        if hasattr(self, \"content\"): return
        self.run()
    def fill(self): self.content = 1
",
    );
    assert_eq!(links, ["self.run -> Box.run"]);
}

#[test]
fn a_call_that_never_returns_hides_no_other_call_of_the_class() {
    let mut links = own_links(
        "from typing import NoReturn
class Box:
    def fail(self) -> NoReturn: raise ValueError
    def run(self): pass
    def use(self, bad):
        if bad: self.fail()
        self.run()
",
    );
    links.sort_unstable();
    assert_eq!(links, ["self.fail -> Box.fail", "self.run -> Box.run"]);
}

#[test]
fn a_typed_field_links_to_its_call_method() {
    let links = own_links(
        "class Match:
    def __call__(self, name): pass
class Box:
    match: Match
    def use(self): self.match(1)
",
    );
    assert_eq!(links, ["self.match -> Match.__call__"]);
}

/// `Box.copy` and `Box.make` do not write the constructor that runs.
fn constructor_links(base: &str) -> Vec<String> {
    let mut links = own_links(&format!(
        "class Base:
{base}    def __init__(self): pass
class Item(Base): pass
class Box(Base):
    kind = Item
    def copy(self): self.__class__()
    def make(self): self.kind()
    def __init__(self): super().__init__()
"
    ));
    links.sort_unstable();
    links
}

#[test]
fn a_constructor_that_the_call_does_not_write_links_only_if_it_runs_alone() {
    let written = "super().__init__ -> Base.__init__";
    assert_eq!(
        constructor_links(""),
        [
            "self.__class__ -> Box.__init__",
            "self.kind -> Base.__init__",
            written
        ]
    );
    let new = "    def __new__(cls): return object.__new__(cls)\n";
    assert_eq!(constructor_links(new), [written]);
}

#[test]
fn a_private_name_of_a_base_and_a_method_of_the_outer_class_stay_open() {
    let links = own_links(
        "class Base:
    def __run(self): pass
class Box(Base):
    def outer(self): pass
    def use(self): self.__run()
    class Inner:
        def use(self): self.outer()
",
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a_scanned_file_with_the_name_of_the_question_file_keeps_its_links() {
    for module in ["plain", "archkeel_members_"] {
        let path = format!("{module}.py");
        let text = "class Box:\n    def run(self): pass\ndef other(x: Box): x.run()\n";
        let tree = Tree::new(&[(path.as_str(), text)]);
        let found = survey_of(&tree, &["."], module, true).source_call_candidates;
        let targets: Vec<_> = found.iter().map(|link| link.target.as_str()).collect();
        assert_eq!(targets, [format!("{module}.Box.run")]);
    }
}

/// The question file has the names `c0`, `f`, `o` and `t` too. `class` is no name for an import.
#[test]
fn a_project_name_never_mixes_with_a_name_of_the_question_file() {
    let class = |name: &str| {
        format!("class {name}:\n    def run(self): pass\n    def use(self): self.run()\n")
    };
    let api = ["c0", "f", "o", "t"].map(class).concat();
    let tree = Tree::new(&[
        ("src/pkg/api.py", api.as_str()),
        ("src/pkg/c0.py", class("c0").as_str()),
        ("src/pkg/class.py", class("Box").as_str()),
    ]);
    let found = survey_of(&tree, &["src"], "pkg", true).source_call_candidates;
    let mut targets: Vec<_> = found.iter().map(|link| link.target.as_str()).collect();
    targets.sort_unstable();
    assert_eq!(
        targets,
        [
            "pkg.api.c0.run",
            "pkg.api.f.run",
            "pkg.api.o.run",
            "pkg.api.t.run",
            "pkg.c0.c0.run",
            "pkg.class.Box.run",
        ]
    );
}

/// Two classes with `run`, and a subclass of the first one that has its own `run`.
const CLASSES: &str = "class Other:
    def run(self): pass
class Base:
    def run(self): pass
class Sub(Base):
    def run(self): pass
";

#[test]
fn the_type_at_the_call_decides_and_not_the_class_of_the_method() {
    for (method, links) in [
        ("def use(self: Other): self.run()", vec!["Other.run"]),
        ("def use(self: \"Other\"): self.run()", vec!["Other.run"]),
        (
            "def use(self):\n        if isinstance(self, Sub): self.run()",
            vec![],
        ),
        ("def use(self): self.run()", vec!["Base.run"]),
        ("def run(self): pass\n    def use(self): isinstance(self, Late) and self.run()", vec![]),
        (
            "def use(self):\n        if hasattr(self, \"x\"): return\n        self.run()\n    def fill(self): self.x = 1",
            vec!["Base.run"],
        ),
    ] {
        let found = own_links(&format!("{CLASSES}class Box(Base):\n    {method}\nclass Late(Box):\n    def run(self): pass\n"));
        let runs = found.iter().filter_map(|link| link.strip_prefix("self.run -> "));
        assert_eq!(runs.collect::<Vec<_>>(), links, "{method}");
    }
}

#[test]
fn a_narrowed_receiver_in_a_dead_branch_stays_open() {
    let found = own_links(&format!(
        "{CLASSES}class Box(Base):
    def use(self):
        if hasattr(self, \"x\"): return
        if isinstance(self, Sub): self.run()
    def fill(self): self.x = 1
"
    ));
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn an_object_that_the_call_makes_stays_open_if_its_class_writes_new() {
    for (members, links) in [
        ("", vec!["Box().run -> Box.run"]),
        ("    def __new__(cls): return Other()\n", vec![]),
    ] {
        let mut found = own_links(&format!(
            "{CLASSES}class Box:\n    def run(self): pass\n{members}def use(): Box().run()\n"
        ));
        found.retain(|link| link.starts_with("Box().run"));
        assert_eq!(found, links, "{members}");
    }
}

#[test]
fn a_second_binding_of_the_name_in_the_class_never_stops_the_scan() {
    for members in [
        "    run = stop\n",
        "    walk = stop\n    def go(self): self.walk()\n",
    ] {
        own_links(&format!(
            "class Box:\n    def run(self): pass\n    def stop(self): pass\n{members}    def use(self): self.run()\n"
        ));
    }
}
