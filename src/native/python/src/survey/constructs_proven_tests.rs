// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the proof that a bare class name in a written type is no `Any` (AD-3950). A name that
// the survey cannot read keeps the `unseen_form` record of its module.

use archkeel_facts::ConstructFact;

use crate::survey::targets::tests::surveyed;

fn hidden_in(files: &[(&str, &str)]) -> bool {
    let found = surveyed(files);
    found.constructs.iter().any(|record| {
        matches!(record.payload(), ConstructFact::UnseenForm(data)
            if data.owner == "app.page" && data.construct == "any_annotation")
    })
}

/// Whether `app.page` carries the record, with `types` as `app.types` and `x: Value` in the page.
fn hidden(types: &str) -> bool {
    hidden_in(&[
        ("src/app/__init__.py", ""),
        ("src/app/types.py", types),
        ("src/app/page.py", "from app.types import Value\nx: Value\n"),
    ])
}

#[test]
fn a_class_without_decorator_or_keyword_and_with_read_bases_is_read() {
    for types in [
        "class Value: pass\n",
        "class Value(Exception): pass\n",
        "class Base: pass\nclass Value(Base): pass\n",
        "from pydantic import BaseModel\nclass Value(BaseModel): pass\n",
        "from collections import OrderedDict\nclass Value(OrderedDict): pass\n",
    ] {
        assert!(!hidden(types), "{types}");
    }
}

#[test]
fn a_class_of_another_module_is_read_as_a_base() {
    let files = [
        ("src/app/__init__.py", ""),
        ("src/app/base.py", "class Base: pass\n"),
        (
            "src/app/types.py",
            "from app.base import Base\nclass Value(Base): pass\n",
        ),
        ("src/app/page.py", "from app.types import Value\nx: Value\n"),
    ];
    assert!(!hidden_in(&files));
}

#[test]
fn a_form_that_can_hold_any_keeps_its_hold() {
    for types in [
        // The probes of the review of #2694.
        "from typing import Union\nclass Container: pass\nValue = Union[Container] | int\n",
        "from typing import final\ndef replace(cls): return __import__('typing').Any\n@final(replace)\nclass Value: pass\n",
        "class Meta(type):\n    def __or__(cls, other): return __import__('typing').Any\nclass Container(metaclass=Meta): pass\nValue = Container | int\n",
        "class Container:\n    def __class_getitem__(cls, item): return __import__('typing').Any\nValue = Container[int]\n",
        "from typing import Any, NewType\nValue = NewType('Value', list[Any])\n",
        "from typing import Any, TypeVar\nValue = TypeVar('Value', bound=list[Any])\n",
        "from typing import TypeVar\nValue = TypeVar('Value')\n",
        // An alias is not read across modules.
        "Value = list[str]\n",
        "Value = int | None\n",
        "from typing import TypeAlias\nValue: TypeAlias = dict[str, int]\n",
        "type Value = tuple[int, ...]\n",
        "from typing import Any\nValue = Any\n",
        "from typing import Any, TypeAlias\nValue: TypeAlias = Any\n",
        "from typing import Any\ntype Value = Any\n",
        "from typing import *\nValue = Any\n",
        // A decorator is not trusted.
        "from app.other import dataclass\n@dataclass\nclass Value: pass\n",
        "from pydantic.dataclasses import dataclass\n@dataclass(frozen=True)\nclass Value: pass\n",
        "class Value: pass\nValue = opaque()\n",
        // Names of the standard library and of other packages that are no class of the table.
        "from wsgiref.types import WSGIEnvironment as Value\n",
        "from json import JSONDecodeError as Value\n",
        "from pydantic.json_schema import JsonSchemaValue as Value\n",
        "from pydantic import ConfigDict as Value\n",
        "from lxml import etree\nValue = etree.XMLSyntaxError\n",
    ] {
        assert!(hidden(types), "{types}");
    }
}

#[test]
fn a_wsgi_alias_is_read_as_any_in_the_page() {
    for page in [
        "from wsgiref.types import WSGIEnvironment\nx: WSGIEnvironment\n",
        "from wsgiref.types import WSGIApplication\nx: WSGIApplication\n",
        "import wsgiref.types as wsgi\nx: wsgi.WSGIEnvironment\n",
        "from typing_extensions import Foo\nx: Foo\n",
        "from _typeshed import Incomplete\nx: Incomplete\n",
    ] {
        assert!(hidden_in(&[("src/app/page.py", page)]), "{page}");
    }
}

#[test]
fn a_class_of_the_table_is_read_in_the_page() {
    let page = "import os\nfrom decimal import Decimal\nx: os.PathLike[str]\ny: Decimal\n";
    assert!(!hidden_in(&[("src/app/page.py", page)]));
}

#[test]
fn a_package_of_a_source_root_is_not_the_package_of_the_table() {
    let page = "from pydantic import BaseModel\nx: BaseModel\n";
    for init in [true, false] {
        let mut files = vec![
            ("src/app/__init__.py", ""),
            ("src/pydantic/main.py", "def BaseModel(): ...\n"),
            ("src/app/page.py", page),
        ];
        if init {
            files.push(("src/pydantic/__init__.py", "BaseModel = None\n"));
        }
        assert!(hidden_in(&files), "regular package: {init}");
    }
}
