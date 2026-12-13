# AD-3238: The Studio frontend is React with React Flow and ELK

**Status.** Accepted. Owner decision for the 5.0 Studio, 2026-12-05. It amends item 7 of
[AD-290](ad-290-archkeel-studio-is-a-local-web-application.md).

**Problem.** AD-290 item 7 says the Studio frontend is TypeScript and Preact 10.29.8, built by
the esbuild 0.28.2 of `tools/browser-runtime`. The code of the React Studio does not follow it. It
uses React 19.2.0, `@xyflow/react` 12.10.0, `elkjs` 0.12.0 and the esbuild 0.25.12 of
`studio/package.json`. A review of the dependency manifests found this difference. A reader of
AD-290 would expect another stack.

**Decision.**
1. The Studio frontend is TypeScript, React, React Flow and ELK. The bundle is built by the
   esbuild of `studio/package.json` through `tools/studio_ui.py`.
2. The Whiteboard uses React Flow for interaction and ELK for layout. ArchKeel does not write
   its own diagram engine.
3. The rest of AD-290 stays: the Studio is a local web application, the security rules of item
   6 stay, the wheel ships the built bundle and not its sources, and users need no Node.
4. Studio code is TypeScript. The Architecture Client is the only code that reads Shared Query
   replies. The Workspace, Whiteboard and Inspector keep the boundaries of
   [AD-3236](ad-3236-use-one-react-workspace-for-all-studio-artifacts.md).

**Rejected.**
- Preact (AD-290 item 7). React Flow targets React. A compatibility layer would add a part that
  ArchKeel must test and keep.
- maxGraph and X6. They were evaluated as alternatives to React Flow. They add a second
  rendering model without removing code that ArchKeel owns today.
- A diagram engine written in ArchKeel. It is code that ArchKeel would own and keep for no
  gain in architecture semantics.

**Consequences.** A new frontend dependency needs its own decision. The packages and versions
above are pinned in `studio/package-lock.json`. The licence notices of the bundled packages are
shipped in `explorer-react-flow-licenses.txt`.
