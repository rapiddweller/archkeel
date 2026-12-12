# AD-3234 Distinguish realization from dependency

The component map draws a declared `requires` dependency with a dashed line
and an open arrow. The interface view draws an explicit `realizes` relation
from a class or enum to an interface with a dashed line and a hollow triangle.
The arrow points to the declared target.

The interface view includes its declared interfaces and their explicit
realizing classes or enums. The class view includes classes, enums and type
aliases, not interface context. Each view lists relevant relationships that it
does not draw. It does not give unsupported kinds a dependency symbol.

The views do not yet draw member or component relationships. The contract does
not prove a binding from a written annotation to an entity.
