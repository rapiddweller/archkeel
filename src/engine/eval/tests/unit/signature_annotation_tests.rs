use archkeel_contract::DeclaredType as T;

use super::{compare, parse, Compared};

fn name(text: &str) -> T {
    T::Name(text.to_owned())
}

#[test]
fn every_builtin_maps_to_its_python_name() {
    for (declared, python) in [
        ("bool", "bool"),
        ("integer", "int"),
        ("number", "float"),
        ("text", "str"),
        ("bytes", "bytes"),
        ("unit", "None"),
    ] {
        assert_eq!(
            compare(&name(declared), python),
            Compared::Same,
            "{declared}"
        );
    }
    assert_eq!(compare(&name("text"), "int"), Compared::Differ);
    assert_eq!(compare(&name("integer"), "str"), Compared::Differ);
}

#[test]
fn the_forms_of_the_table_map() {
    let list = T::List(Box::new(name("text")));
    assert_eq!(compare(&list, "list[str]"), Compared::Same);
    assert_eq!(compare(&list, "typing.List[str]"), Compared::Same);
    assert_eq!(compare(&list, "list[int]"), Compared::Differ);
    assert_eq!(compare(&list, "dict[str, int]"), Compared::Differ);
    let optional = T::Optional(Box::new(name("text")));
    for form in [
        "str | None",
        "None | str",
        "Optional[str]",
        "Union[str, None]",
    ] {
        assert_eq!(compare(&optional, form), Compared::Same, "{form}");
    }
    assert_eq!(compare(&optional, "str"), Compared::Differ);
}

#[test]
fn the_map_and_tuple_forms_map() {
    let map = T::Map(Box::new(name("text")), Box::new(name("integer")));
    assert_eq!(compare(&map, "dict[str, int]"), Compared::Same);
    assert_eq!(
        compare(&map, "dict [\n    str ,\n    int,\n]"),
        Compared::Same
    );
    assert_eq!(compare(&map, "dict[str, str,]"), Compared::Differ);
    assert_eq!(compare(&map, "Dict[str, str]"), Compared::Differ);
    let tuple = T::Tuple(vec![name("text"), name("integer")]);
    assert_eq!(compare(&tuple, "tuple[str, int]"), Compared::Same);
    assert_eq!(compare(&tuple, "tuple[str]"), Compared::Differ);
    // A declared named type has no mapping: never matched by name or by suffix.
    for form in ["Order", "models.Order", "Other", "str"] {
        assert_eq!(
            compare(&name("shop.Order"), form),
            Compared::Unmapped,
            "{form}"
        );
    }
    assert_eq!(
        compare(&T::List(Box::new(name("Order"))), "list[Order]"),
        Compared::Unmapped
    );
    // A proven difference elsewhere still wins over a named type.
    let pair = T::Tuple(vec![name("Order"), name("integer")]);
    assert_eq!(compare(&pair, "tuple[Order, str]"), Compared::Differ);
}

#[test]
fn spacing_does_not_join_names_or_read_comments_and_string_contents() {
    assert!(parse("A.B").is_some());
    assert!(parse("A B").is_none());
    let map = T::Map(Box::new(name("text")), Box::new(name("integer")));
    for form in [
        "dict[str, # int\n bytes,]",
        "dict[str, 'int, bytes',]",
        "dict[str, '''int''',]",
        "dict[str, i nt,]",
        "dict[str, int,,]",
    ] {
        assert_eq!(compare(&map, form), Compared::Unmapped, "{form}");
    }
}

#[test]
fn a_dotted_name_is_never_reduced_to_its_last_segment() {
    let list = T::List(Box::new(name("text")));
    assert_eq!(compare(&list, "typing.List[str]"), Compared::Same);
    assert_eq!(compare(&list, "builtins.list[str]"), Compared::Same);
    assert_eq!(compare(&list, "mymod.list[str]"), Compared::Unmapped);
    assert_eq!(compare(&name("text"), "mymod.str"), Compared::Unmapped);
}

#[test]
fn a_form_outside_the_table_is_never_a_guessed_difference() {
    for form in [
        "Any",
        "Callable[[int], str]",
        "Literal['a']",
        "Alias",
        "int | str | None",
        "list[",
        "x y",
    ] {
        assert_eq!(compare(&name("text"), form), Compared::Unmapped, "{form}");
    }
    assert_eq!(
        compare(
            &T::Result(Box::new(name("text")), Box::new(name("text"))),
            "str"
        ),
        Compared::Unmapped
    );
    // A proven difference in one argument wins over an unmapped argument.
    let tuple = T::Tuple(vec![name("text"), name("integer")]);
    assert_eq!(compare(&tuple, "tuple[Any, str]"), Compared::Differ);
}
