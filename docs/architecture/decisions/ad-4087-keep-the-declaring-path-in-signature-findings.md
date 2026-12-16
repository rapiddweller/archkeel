# AD-4087 Keep the declaring path in signature findings

Report used `provides` for all signature findings. A qualified name
alone cannot distinguish an interface operation from a type method.

Contract records the path when it projects the operation. Eval carries
that path or names the type or constant it checks. Report adds the
component ID. Studio and MCP read the same reference.

Eval keys differences and missing measurements by declaration path.
This changes S8 IDs once. The old key merged distinct declarations.
Operation and method holds use the same path. An active method cannot
retire a planned interface operation with the same name.

The signature tests check an interface operation, a type, a method
and a constant against the published verification findings.

The owner approved the narrow contract revision on 2026-12-16.
Eval reads `RelatedSignature.declared`, `RelatedSignature.relation`
and `DeclaredSignature.declaration`. Report reads the declaration
of `MismatchedSignature`. These reads preserve the path from Contract.

The revision binds twelve Model methods and three public constants.
It declares `StarExport` and `Constructed` and corrects `Section.Unknowns`.
The name does not prove the shape of `Vec<Record<GapFact>>`.
