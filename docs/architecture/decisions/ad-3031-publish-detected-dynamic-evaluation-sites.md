# AD-3031 Publish detected dynamic evaluation sites

The TypeScript producer records direct `eval`, `Function` construction and calls, code-valued
timers, and document writes that can inject script. A timer is bounded when its written argument
is a function or names a function declaration in scope. A plain string document write without
`<script` is bounded. An opaque argument or an escaped string is not bounded.

A member write is bounded when its receiver is a local object literal, array or class with a
known scope and no reassignment. A parameter, import, loop binding or expression-derived receiver
is not bounded. The reader does not follow aliases. It retains existing unresolved holds.

The same reader serves ordinary files and admitted assemblies. A scope hold alone does not name
an observed operation. The producer rejects the alternative of treating an opaque operation as
absent. It still marks the assembled runtime inventory incomplete.

Computed dispatch remains a limit. The control `globalThis['Fun'+'ction'](code)` gives an
unresolved global access, not an exact operation window. The tests cover this limit, each named
dynamic form, bounded timers and receivers, and their assembly attribution.
