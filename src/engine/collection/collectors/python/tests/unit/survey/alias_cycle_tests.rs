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
        "A = Literal[\"A\"]\nB = Union[A, Literal[\"x\"]]\n",
        "class Node:\n    left: Optional[\"Node\"]\n    right: \"Node\"\n    def add(self, node: \"Node\") -> \"Node\": return node\n",
        "J = Union[List[\"J\"], int]\n",
        "A = List[\"J\"]\nJ = Union[A, int]\n",
        "J = Union[Dict[str, \"J\"], List[\"J\"]]\n",
        "A = Union[Dict[str, \"J\"], List[\"J\"]]\nJ = Union[A, int]\n",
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

#[test]
fn a_name_with_more_bindings_still_states_the_limit() {
    let cycle = "O = Dict[str, \"J\"]\nA = List[\"J\"]\nJ = Union[O, A]\nk = H(J)\n";
    for more in [
        "def q(J): return J\n",
        "def q():\n    J = 1\n    return J\n",
        "class K:\n    J: int\n",
        "z = [J for J in range(3)]\n",
        "del J\n",
    ] {
        let (links, limits, _) = links_and_limits(&format!("{cycle}{more}"));
        assert!(links.contains(&"H".to_owned()), "{more}");
        assert_eq!(limits.len(), 2, "{more}{limits:?}");
    }
    let body = |head: &str| {
        format!("{head}\n    O = Dict[str, \"J\"]\n    A = List[\"J\"]\n    J = Union[O, A]\n    k = H(J)\n")
    };
    for (one, two) in [("def f():", "def g():"), ("if H:", "else:")] {
        let (_, limits, _) = links_and_limits(&format!("{}{}", body(one), body(two)));
        assert_eq!(limits.len(), 4, "{one}{limits:?}");
    }
    for other in [
        "O = Dict[str, \"K\"]\nA = List[\"J\"]\nJ = Union[O, A]\nK = J\nk = H(J)\n",
        "O = Dict[\"J\", \"J\"]\nA = List[\"J\"]\nJ = Union[O, A]\nk = H(J)\n",
        "X = O = Dict[str, \"J\"]\nY = A = List[\"J\"]\nZ = J = Union[O, A]\nk = H(J)\n",
        "O = Dict[str, \"J\"]\nA = List[\"J\"]\nJ = Union[O, A, Literal[\"J\"]]\nk = H(J)\n",
    ] {
        let (_, limits, _) = links_and_limits(other);
        assert_eq!(limits.len(), 2, "{other}{limits:?}");
    }
}

#[test]
fn a_string_below_literal_is_a_value_and_no_name() {
    for (import, literal) in [
        ("from typing import Literal", "Literal"),
        ("import typing", "typing.Literal"),
        ("import typing as t", "t.Literal"),
        ("from typing import Literal as L", "L"),
        ("from typing import Literal\nL = Literal", "L"),
    ] {
        let text = format!(
            "from typing import List, Union, overload\n{import}
class R1:
    def go(self): pass
class R2:
    def go(self): pass
Op1 = {literal}[\"Tag\"]
Op2 = List[{literal}[\"Tag\"]]
Tag = Union[Op1, Op2]
class Ov:
    @overload
    def pick(self, k: {literal}[\"Tag\"]) -> R1: ...
    @overload
    def pick(self, k: str) -> R2: ...
    def pick(self, k): return k
def use(o: Op1, v: Ov):
    r = v.pick(o)
    r.go()
"
        );
        let tree = Tree::new(&[("src/pkg/api.py", text.as_str())]);
        let found = survey_of(&tree, &["src"], "pkg", true);
        let links = found.source_call_candidates.iter();
        let go: Vec<_> = links.filter(|link| link.expression == "r.go").collect();
        assert_eq!(go.len(), 1, "{import}");
        assert_eq!(go[0].target, "pkg.api.R1.go", "{import}");
        assert!(
            found.coverage.source_call_limitations.is_empty(),
            "{import}"
        );
    }
}

#[test]
fn a_string_argument_of_a_call_is_a_value_and_no_name() {
    let text = "from typing import List, Literal, overload
class R1:
    def go(self): pass
class R2:
    def go(self): pass
@overload
def get(k: Literal[\"host\"]) -> List[R1]: ...
@overload
def get(k: str) -> List[R2]: ...
def get(k): return k
def use():
    url = get(\"host\")[0]
    host = get(\"url\")[0]
    url.go()
    host.go()
";
    let tree = Tree::new(&[("src/pkg/api.py", text)]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let links = found.source_call_candidates.iter();
    let mut go: Vec<_> = links
        .filter(|link| link.expression.ends_with(".go"))
        .map(|link| (link.expression.as_str(), link.target.as_str()))
        .collect();
    go.sort_unstable();
    assert_eq!(
        go,
        [("host.go", "pkg.api.R2.go"), ("url.go", "pkg.api.R1.go")]
    );
    assert!(found.coverage.source_call_limitations.is_empty());
}

#[test]
fn only_a_union_joins_types_with_an_operator() {
    let text = "from pathlib import Path
def use(root: Path):
    outside = root / \"secret.txt\"
    secret = outside / \"outside\"
    return secret
";
    let tree = Tree::new(&[("src/pkg/api.py", text)]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let limits = found.coverage.source_call_limitations;
    assert!(limits.is_empty(), "{limits:?}");
}
