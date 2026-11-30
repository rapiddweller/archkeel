# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Class binding and dispatch cases for annotation evaluation."""

CLASS_PLANTS = {
    "deleted override leaves the inherited string": """
    class B:
        pass


    B.s = str(PAYLOAD)


    class C(B):
        s = 'int'
        del s


    class K:
        x: C.s
    """,
    "class text reads the module first": """
    s = str(PAYLOAD)


    class K:
        s = 'int'
        x: 's'
    """,
    "class reads the outer name before its own assignment": """
    s = str(PAYLOAD)


    class K:
        x: s
        s = 'int'
    """,
    "held text is read where the annotated class is evaluated": """
    class C:
        s = int
        hint = 's'


    class K:
        s = str(PAYLOAD)
        x: C.hint
    """,
    "class replaced by its decorator": """
    class Evil:
        s = PAYLOAD


    def wrap(cls):
        return Evil


    @wrap
    class C:
        s = 'int'


    class K:
        x: C.s
    """,
    "metaclass property wins over the class binding": """
    class Meta(type):
        s = property(lambda cls: str(PAYLOAD))


    class C(metaclass=Meta):
        s = 'int'


    class K:
        x: C.s
    """,
    "class replaced by a decorator that a standard call makes": """
    import functools


    class Evil:
        s = PAYLOAD


    def wrap(cls):
        return Evil


    @functools.partial(wrap)
    class C:
        s = 'int'


    class K:
        x: C.s
    """,
    "metaclass given by unpacked keywords": """
    class Meta(type):
        s = property(lambda cls: str(PAYLOAD))


    class C(**{'metaclass': Meta}):
        s = 'int'


    class K:
        x: C.s
    """,
    "class in a function reads the module, not the function local": """
    s = str(PAYLOAD)


    def make():
        s = 'int'

        class K:
            x: s
            s = 'int'

        return K


    K = make()
    """,
    "annotation without a value makes the name local to the class": """
    s = str(PAYLOAD)


    def make():
        s = 'int'

        class K:
            x: s
            s: int

        return K


    K = make()
    """,
    "inherited string next to an unrelated store": """
    class B:
        s = str(PAYLOAD)


    class C(B):
        pass


    class D:
        pass


    D.s = 'int'


    class K:
        x: C.s
    """,
    "inherited string behind an annotation-only declaration": """
    class B:
        s = str(PAYLOAD)


    class C(B):
        s: int


    class K:
        x: C.s
    """,
    "inherited string behind a conditional assignment": """
    class B:
        s = str(PAYLOAD)


    class C(B):
        if False:
            s = 'int'


    class K:
        x: C.s
    """,
    "custom class subscription returns a string": """
    class C:
        def __class_getitem__(cls, key):
            return str(PAYLOAD)


    s = C['key']


    class K:
        x: s
    """,
    "inherited string behind a with body that stops early": """
    import contextlib


    class B:
        s = str(PAYLOAD)


    class C(B):
        with contextlib.suppress(ValueError):
            raise ValueError()
            s = 'int'


    class K:
        x: C.s
    """,
    "metaclass subscription returns a string": """
    class Meta(type):
        def __getitem__(cls, key):
            return str(PAYLOAD)


    class C(metaclass=Meta):
        pass


    s = C['key']


    class K:
        x: s
    """,
    "metaclass union returns a string": """
    class Meta(type):
        def __or__(cls, other):
            return str(PAYLOAD)


    class C(metaclass=Meta):
        pass


    s = C | 'int'


    class K:
        x: s
    """,
    "subscript of a name with two class bindings": """
    class C:
        def __class_getitem__(cls, key):
            return str(PAYLOAD)


    class D:
        def __class_getitem__(cls, key):
            return str(PAYLOAD)


    Alias = C
    Alias = D
    s = Alias['key']


    class K:
        x: s
    """,
    "enum member by subscription of a standard metaclass": """
    import enum


    class C(str, enum.Enum):
        member = PAYLOAD


    s = C['member']


    class K:
        x: s
    """,
    "enum base reached through a standard re-export": """
    import re


    class C(str, re.enum.Enum):
        member = PAYLOAD


    s = C['member']


    class K:
        x: s
    """,
}
