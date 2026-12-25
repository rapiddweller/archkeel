// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::survey::targets::tests::survey_of;
use archkeel_facts::envelope::CollectionState;
use archkeel_source::test_tree::Tree;

/// The calls that link and the stated limits. The first form below hangs `ty` if it is not handled.
fn links_and_limits(text: &str) -> (Vec<String>, Vec<String>, bool) {
    let text = format!(
        "from typing import Dict, List, Literal, Optional, TypeAlias, Union\nclass H: pass\n{text}def use(): return H(J)\n"
    );
    let tree = Tree::new(&[("src/pkg/api.py", text.as_str())]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let links = found.source_call_candidates.into_iter();
    (
        links.map(|link| link.expression).collect(),
        found.coverage.source_call_limitations,
        found.source_call_coverage == CollectionState::Complete,
    )
}

#[test]
fn an_alias_that_names_itself_over_other_aliases_states_its_limit() {
    for (text, lines) in [
        ("def f():\n    O = Dict[str, \"J\"]\n    A = List[\"J\"]\n    J = Union[O, A]\n    return H(J)\n", vec![4, 5]),
        ("O = Dict[str, \"J\"]\nA = List[\"J\"]\nJ = Union[O, A]\n", vec![3, 4]),
        ("O = Dict[str, Optional[\"J\"]]\nA = List[\"J | None\"]\nJ = Union[O, A]\n", vec![3, 4]),
        ("A = List[\"J\"]\nJ = Union[A, Dict[str, \"J\"]]\n", vec![3, 4]),
        ("O: TypeAlias = Dict[str, \"J\"]\nA: TypeAlias = List[\"J\"]\nJ: TypeAlias = Union[O, A]\n", vec![3, 4]),
        ("O = Dict[str, \"J\"]\nA = List[\"J\"]\nK = Union[O, A]\nJ = K\n", vec![3, 4]),
        ("class C:\n    O = Dict[str, \"J\"]\n    A = List[\"J\"]\n    J = Union[O, A]\n    def m(self, j=H(J)): return H(j)\n", vec![4, 5]),
    ] {
        let (links, limits, complete) = links_and_limits(text);
        assert!(links.contains(&"H".to_owned()), "{text}");
        let expected = lines
            .iter()
            .map(|line| format!("src/pkg/api.py:{line}: the type alias `"));
        assert!(
            limits.len() == lines.len()
                && limits.iter().zip(expected).all(|(limit, start)| limit.starts_with(&start)),
            "{text}{limits:?}"
        );
        assert!(!complete, "{text}");
    }
}

#[test]
fn other_strings_state_no_limit() {
    for text in [
        // A dictionary read has the same form, but its names are bound more than once.
        "def up(tree, node):\n    while node:\n        key = node[\"parent\"]\n        node = tree[key]\n        parent = key[\"key\"]\n",
        "A = Literal[\"A\"]\nB = Union[A, Literal[\"x\"]]\n",
        "class Node:\n    left: Optional[\"Node\"]\n    right: \"Node\"\n    def add(self, node: \"Node\") -> \"Node\": return node\n",
        "J = Union[List[\"J\"], int]\n",
        "A = List[\"J\"]\nJ = Union[A, int]\n",
        "J = Union[Dict[str, \"J\"], List[\"J\"]]\n",
        "O = Dict[str, \"J\"]\nA = List[\"J\"]\nJ = Union[O, int]\nJ = int\n",
        "O = Dict[str, \"int\"]\nA = List[\"O\"]\n",
        "def pair():\n    first = H(\"last\")\n    last = H(first)\n    return last\n",
        "O = \"J\"\nJ = \"O\"\n",
    ] {
        let (links, limits, complete) = links_and_limits(text);
        assert!(links.contains(&"H".to_owned()), "{text}");
        assert!(limits.is_empty() && complete, "{text}{limits:?}");
    }
}

#[test]
fn explicit_aliases_over_two_modules_return_without_a_limit() {
    // Without `TypeAlias`, `ty` does not return for this cycle: the documented workaround (AD-4408).
    let tree = Tree::new(&[
        (
            "src/pkg/parts.py",
            "from typing import Dict, List, TYPE_CHECKING, TypeAlias\n\
             if TYPE_CHECKING:\n    from pkg.whole import J\n\
             O: TypeAlias = Dict[str, \"J\"]\nA: TypeAlias = List[\"J\"]\n",
        ),
        (
            "src/pkg/whole.py",
            "from typing import TypeAlias, Union\nfrom pkg.parts import O, A\n\
             J: TypeAlias = Union[O, A]\nclass H: pass\ndef use(): return H(J)\n",
        ),
    ]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    assert_eq!(found.source_call_candidates[0].target, "pkg.whole.H");
    assert!(found.coverage.source_call_limitations.is_empty());
}
