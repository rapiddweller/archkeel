# AD-4098: Stop at the installed package boundary

Status: accepted by the owner. Supersedes the recursive package checks of AD-798 and AD-812.

The TypeScript collector resolves each project import with the compiler. Keep the package,
the source site and the direct runtime target check when a declaration supplies the types.
A link to workspace source is not proof of an external package.
For a value import, use the runtime package. An unresolved implementation leaves a gap.
For a type-only import, keep the declaration package.

Do not follow imports or evaluate loaders inside an installed library. Those operations
do not belong to the importing project. This also retires the recursive witnesses of AD-4057
for new scans. Historical reports keep their evidence.

We reject package exceptions and a filter in Studio. Both leave the wrong scope in Eval.
A PASS covers written project dependencies. It says nothing about code a library can load.
