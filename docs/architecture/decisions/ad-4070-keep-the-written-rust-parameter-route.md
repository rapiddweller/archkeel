# AD-4070 Keep the written Rust parameter route

AD-3026 requires compiler evidence for the facade of a method call.
For an inherent method, rustc identifies the receiver binding, parameter
and selected owner. Use the existing written type route when the binding
is the whole parameter and its written type names that exact owner.
References preserve the route. An import can rename the type.

Do not follow local assignments, shadowed names, destructuring or a
different owner after dereference. The parameter type does not establish
the route of a trait implementation. Keep the existing rules for fields,
multiple published names and missing member grants. Eval owns permission.

The previous precision test expected UNKNOWN for a direct parameter call.
It now checks the written route. The trait call still expects UNKNOWN.
