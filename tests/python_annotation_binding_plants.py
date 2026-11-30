# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Lexical and module binding cases for annotation evaluation."""

BINDING_PLANTS = {
    "store in a function with the written value of that scope": """
    s = str(PAYLOAD)


    class C:
        s = 'int'


    def f():
        C.s = s


    f()


    class K:
        x: C.s
    """,
    "standard module written through an alias": """
    import contextlib

    alias = contextlib
    alias.AbstractContextManager = str(PAYLOAD)


    class K:
        x: contextlib.AbstractContextManager
    """,
    "standard module written through a parameter": """
    import inspect


    def patch(module):
        module.Signature = PAYLOAD


    patch(inspect)


    class K:
        x: inspect.Signature
    """,
    "global declaration reads the module": """
    s = str(PAYLOAD)


    def outer():
        s = 'int'

        def inner():
            global s

            class K:
                x: s

            return K

        return inner()


    K = outer()
    """,
    "quoted annotation reads the module globals": """
    s = str(PAYLOAD)


    def make():
        s = 'int'

        def f(x: 's'):
            pass

        return f


    K = make()
    """,
    "item of a standard mapping": """
    import os

    os.environ["HINT"] = PAYLOAD
    s = os.environ['HINT']


    class K:
        x: s
    """,
    "nonlocal write through a function without the name": """
    def outer():
        s = 'int'

        def middle():
            def inner():
                nonlocal s
                s = PAYLOAD

            inner()

        middle()

        class K:
            x: s

        return K


    K = outer()
    """,
    "global write of a local value": """
    s = 'int'


    def patch():
        global s
        value = str(PAYLOAD)
        s = value


    patch()


    class K:
        x: s
    """,
    "static method writes a module it gets": """
    import contextlib


    class Patch:
        @staticmethod
        def patch(module):
            module.AbstractContextManager = PAYLOAD


    Patch.patch(contextlib)


    class K:
        x: contextlib.AbstractContextManager
    """,
    "name of the module written through an alias of the module": """
    import app.consumer as me

    s = 'int'
    me.s = str(PAYLOAD)


    class K:
        x: s
    """,
    "method called with a module as its first argument": """
    import contextlib


    class Patch:
        def patch(self):
            self.AbstractContextManager = PAYLOAD


    Patch.patch(contextlib)


    class K:
        x: contextlib.AbstractContextManager
    """,
    "name created in the module through an alias of the module": """
    import app.consumer as me

    me.s = str(PAYLOAD)


    class K:
        x: s
    """,
    "standard attribute written by a comprehension target": """
    import contextlib

    [None for contextlib.AbstractContextManager in [PAYLOAD]]


    class K:
        x: contextlib.AbstractContextManager
    """,
    "module name created through an alias despite a class binding": """
    import app.consumer as me

    me.s = str(PAYLOAD)


    class K:
        s = 'int'
        x: 's'
    """,
    "receiver shadowed later in a class body": """
    import contextlib


    class Patch:
        contextlib.AbstractContextManager = PAYLOAD
        import inspect as contextlib


    class K:
        x: contextlib.AbstractContextManager
    """,
    "receiver shadowed by a comprehension target": """
    import contextlib
    import inspect as m

    [None for m in [contextlib] for m.AbstractContextManager in [PAYLOAD]]


    class K:
        x: contextlib.AbstractContextManager
    """,
    "receiver shadowed by a lambda parameter": """
    import contextlib
    import inspect as m

    (lambda m: [None for m.AbstractContextManager in [PAYLOAD]])(contextlib)


    class K:
        x: contextlib.AbstractContextManager
    """,
    "standard module written through a standard re-export": """
    import contextlib
    import os

    contextlib.os.EX_OK = PAYLOAD


    class K:
        x: os.EX_OK
    """,
}
