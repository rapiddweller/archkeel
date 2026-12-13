// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the proof that a name in a written type is no `Any` (AD-3950). A name that the survey
// cannot read keeps the `unseen_form` record of its module; a name that it reads does not.

use archkeel_facts::ConstructFact;

use crate::survey::targets::tests::surveyed;

/// Whether `app.page` carries an `unseen_form` record of `any_annotation`, with `types` as `app.types`.
fn hidden(types: &str, page: &str) -> bool {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/types.py", types),
        ("src/app/page.py", page),
    ]);
    found.constructs.iter().any(|record| {
        matches!(record.payload(), ConstructFact::UnseenForm(data)
            if data.owner == "app.page" && data.construct == "any_annotation")
    })
}

const USE: &str = "from app.types import Value\nx: Value\n";

#[test]
fn a_name_that_holds_no_any_is_read_across_modules() {
    for types in [
        "Value = list[str]\n",
        "Value = int | None\n",
        "from typing import Annotated\nValue = Annotated[str, 'meta']\n",
        "from typing import TypeAlias\nValue: TypeAlias = dict[str, int]\n",
        "type Value = tuple[int, ...]\n",
        "from typing import Union\nValue = Union[int, 'Value']\n",
        "Value = int | list['Value']\n",
        "Inner = int\nValue = list[Inner]\n",
        "from collections.abc import Mapping\nValue = Mapping[str, list[int]]\n",
        "from typing import Optional\nValue = Optional[dict[str, int]]\n",
        "from typing import TypeVar\nValue = TypeVar('Value')\n",
        "from pydantic import StrictInt, StrictStr\nValue = StrictStr | StrictInt\n",
        "from pydantic import StrictStr, Field\nfrom typing import Annotated\nValue = Annotated[StrictStr, Field(min_length=1)]\n",
        "from pydantic import BaseModel, JsonValue\nValue = list[JsonValue | BaseModel]\n",
        "class Value: pass\n",
        "from typing import Protocol, runtime_checkable\n@runtime_checkable\nclass Value(Protocol): ...\n",
        "from pydantic.dataclasses import dataclass\n@dataclass(frozen=True)\nclass Value: pass\n",
    ] {
        assert!(!hidden(types, USE), "{types}");
    }
}

#[test]
fn an_alias_of_an_alias_in_another_module_is_read() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/a.py", "Inner = int\n"),
        (
            "src/app/b.py",
            "from app.a import Inner\nOuter = list[Inner]\n",
        ),
        ("src/app/page.py", "from app.b import Outer\nx: Outer\n"),
    ]);
    assert!(found.constructs.iter().all(|record| !matches!(
        record.payload(),
        ConstructFact::UnseenForm(data) if data.construct == "any_annotation"
    )));
}

#[test]
fn a_standard_library_name_is_read_but_the_typing_modules_are_not() {
    let read = "import os\nfrom json import JSONDecoder\nx: os.PathLike[str]\ny: JSONDecoder\n";
    assert!(!hidden("", read));
    for page in [
        "from typing_extensions import Foo\nx: Foo\n",
        "from _typeshed import Incomplete\nx: Incomplete\n",
        "from typing import Foo\nx: Foo\n",
        "from wsgiref.types import WSGIEnvironment\nx: WSGIEnvironment\n",
        "from wsgiref.types import WSGIApplication\nx: WSGIApplication\n",
        "import wsgiref.types as wsgi\nx: wsgi.WSGIEnvironment\n",
        "from json import JSONDecodeError\nx: JSONDecodeError\n",
        "import typing\nx: typing.Foo\n",
    ] {
        assert!(hidden("", page), "{page}");
    }
}

#[test]
fn a_name_that_can_hold_any_keeps_its_hold() {
    for types in [
        "from typing import Any\nValue = Any\n",
        "from typing import Any, Annotated\nValue = Annotated[Any, 'meta']\n",
        "from typing import Any\nValue = 'list[Any]'\n",
        "from typing import Any, TypeAlias\nValue: TypeAlias = Any\n",
        "from typing import Any\ntype Value = Any\n",
        "from typing import Any\nValue = int | list['Value'] | Any\n",
        "import typing\nValue = typing.Any\n",
        "from typing import *\nValue = Any\n",
        "from typing import Any as Anything\nValue = list[Anything]\n",
        "from outside import Foo\nValue = list[Foo]\n",
        "from pydantic.json_schema import JsonSchemaValue\nValue = list[JsonSchemaValue]\n",
        "from pydantic import ConfigDict\nValue = ConfigDict\n",
        "from pydantic import FieldInfo\nValue = FieldInfo\n",
        "from lxml import etree\nValue = etree.XMLSyntaxError\n",
        "Value = list[str]\nValue = opaque()\n",
        "Value = opaque()\n",
        "A = list['B']\nB = list['A']\nValue = A\n",
        "from app.other import TypeVar\nValue = TypeVar('Value')\n",
        "from typing import Any, NewType\nValue = NewType('Value', list[Any])\n",
        "from typing import NewType\nValue = NewType('Value', int)\n",
        "from typing import Any, TypeVar\nValue = TypeVar('Value', bound=list[Any])\n",
        "from typing import Any, TypeVar\nValue = TypeVar('Value', list[Any], int)\n",
        "from typing import Any, TypeVar\nValue = TypeVar('Value', default=list[Any])\n",
        "from typing import TypeVar\nValue = TypeVar('Value', bound=int)\n",
        "class Container:\n    def __class_getitem__(cls, item): return __import__('typing').Any\nValue = Container[int]\n",
        "from app.other import Container\nValue = Container[int]\n",
        "class Box: pass\nValue = Box[int]\n",
        "class Meta(type):\n    def __or__(cls, other): return __import__('typing').Any\nclass Container(metaclass=Meta): pass\nValue = Container | int\n",
        "class Meta(type):\n    def __ror__(cls, other): return __import__('typing').Any\nclass Container(metaclass=Meta): pass\nValue = int | Container\n",
        "class Container: pass\nValue = list[Container | None]\n",
        "class Container: pass\nValue = Container | None\n",
        "class Container: pass\nValue = 'Container | int'\n",
        "class Container: pass\nInner = Container\nValue = Inner | None\n",
        "from app.other import dataclass\n@dataclass\nclass Value: pass\n",
        "def mark(cls): return cls\n@mark\nclass Value: pass\n",
        "class Value: pass\nValue = opaque()\n",
    ] {
        assert!(hidden(types, USE), "{types}");
    }
}

#[test]
fn a_shadowed_typing_module_holds_every_annotation() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/typing.py", "Any = 1\n"),
        ("src/app/page.py", "x: int\n"),
    ]);
    assert!(found.constructs.iter().any(|record| matches!(
        record.payload(),
        ConstructFact::UnseenForm(data) if data.construct == "any_annotation"
    )));
}

#[test]
fn a_trusted_decorator_of_a_source_root_package_is_not_trusted() {
    let page = "from pydantic.dataclasses import dataclass\n@dataclass\nclass Value: pass\n";
    let fake = "from typing import Any\ndef dataclass(cls): return Any\n";
    // A regular package, and a namespace package without `__init__.py`.
    for init in [true, false] {
        let mut files = vec![
            ("src/app/__init__.py", ""),
            ("src/pydantic/dataclasses.py", fake),
            ("src/app/types.py", page),
            ("src/app/page.py", USE),
        ];
        if init {
            files.push(("src/pydantic/__init__.py", ""));
        }
        let found = surveyed(&files);
        assert!(
            found
                .constructs
                .iter()
                .any(|record| matches!(record.payload(),
                ConstructFact::UnseenForm(data)
                    if data.owner == "app.page" && data.construct == "any_annotation")),
            "regular package: {init}"
        );
    }
}
