# AD-4524 Keep Python signature source text

The collector takes parameter annotations, return annotations and defaults from their source
ranges. Type shapes keep that spelling. The bindings still come from the syntax and the scope.
This removes the expression printers. The matching Ruff printer changes some annotation
comparisons, for example by adding parentheses to `dict[str, int]`.

Eval compares Python annotation text. It accepts spaces and line breaks around the delimiters
it reads. A comma after multiple subscript arguments does not add an argument. Eval keeps
comments, triple quotes, and a space or line break inside a dotted name outside its comparison.
It also leaves a single argument with a trailing comma unmapped.

Explorer and Studio receive the written spelling and can display it. Exact signature text
comparisons can report changes in spelling. This decision adds no source normalizer.
