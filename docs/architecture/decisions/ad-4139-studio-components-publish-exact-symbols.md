# AD-4139: Studio components publish exact symbols

**Status.** Agent decision. The architect approved Studio interfaces, December 2026.
Applies [AD-4107](ad-4107-govern-structural-boundaries.md) and [AD-4103](ad-4103-grant-a-named-provider-interface.md).

**Cause.** The Studio part had 13 components and no `provides`. Each component listed most of its own
modules as whole-module ports (`modules`). Any module that a consumer imported was public. For example, `story`
published six modules, and the Application used two. An import of an internal module was legal.

**Decision.**

1. Each Studio provider publishes the exact symbols that other components import. It groups the callable ones in
   named interfaces (`provides`) by capability. It declares types, enumerations, classes, contexts and tables as
   bound `opaque` types. It declares primitive and list values as `constants`. The Application is the
   composition root and publishes nothing.
2. A provider declares no `modules` port. A new export of a published module stays private until the
   provider names it.
3. A consumer keeps its module grants (`requires.modules`). A symbol selector in `through` is not possible
   for TypeScript (see Limits). `interface_boundary` checks the symbol of each import against the
   published set. `complete_requires` checks the module.
4. A binding names the module that the consumer imports, for example the facade `studio-api.ts` and not
   the module that defines the symbol. The component publishes that facade.

**Owner moves.** Three imports used a module that was not the owner of the symbol. Each is fixed at its owner.

| Before | After |
| --- | --- |
| `design-model/contracts.ts` re-exported `JsonValue` of `model` | consumers import `JsonValue` from `model` |
| `workspace/architecture-tree.ts` re-exported the type `ArchitectureTree` of `workspace/contracts.ts` | consumers import it from `workspace/contracts.ts` |
| `inspector/SourceExcerpt.tsx` defined `SourcePage`, the reply type of `api` `fetchSource` | `api/studio-api.ts` publishes `SourcePage`; `story` and `inspector` import it from there |

**Limits.** The TypeScript collector states `dependency_symbols: Unsupported` and
`publication_surface: Supported` (`collectors/typescript/src/lib.rs`). Measured on this tree:

- A consumer `through` selector that names a symbol (`module:Symbol`) gives REQUIRES UNKNOWN: "the
  profile cannot decide <component>".
- A `types` or `uses` entry on a consumer grant gives REQUIRES UNKNOWN: "collector states no member-access
  evidence for grant.uses".

So no Studio consumer can select an interface. When the collector states these facts, change each
consumer to `through` the interface it uses and remove its module list. The interfaces already exist.

**Counterexamples.** A planted import of `fetchScopedOverview` (a symbol of `api/studio-api.ts` that no
interface names) in `atlas/chart.ts`, and of `publicSurface` (an internal module of `uml`) in
`whiteboard/layers.ts`, each gave INTERFACE-BOUNDARY FAIL and REQUIRES FAIL. The system verdict was FAIL.
The plants are removed.

**Not done.** `uml` and `inspector` publish from several modules. Neither has an index module. A barrel
file would only re-export, so none is added. Type grants cannot be narrowed below the module until the
collector supports them.
