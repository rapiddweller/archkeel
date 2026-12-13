# AD-3244 The Studio bundle is built and not committed

**Status.** Accepted. Amends the committed bundle in point 7 of [AD-290](ad-290-archkeel-studio-is-a-local-web-application.md).

**Decision.** Commit TypeScript as the Studio program source. Python runs the pinned TypeScript
compiler and esbuild and collects the licence notices. Git ignores the generated JavaScript,
CSS and licence notices. Hand-written assets stay in Git.

Build the assets before packaging. The wheel and the source distribution carry the finished
bundle and the client modules that the server needs. A wheel built from that source distribution
uses the same assets. The installed Studio needs no Node.js.

**Reason.** Generated files add changes to reviews and cause conflicts between branches.
The TypeScript is the source for each build.

**Rejected.** Mark the bundle as generated in `.gitattributes`. This hides changes in some
reviews but keeps the merge conflicts and the second copy in Git.

**Consequences.** Developers and CI need Node.js 22 and the pinned dependencies to build the
assets. One pytest fixture builds missing or stale assets for tests that use them. The
`--check` build uses a temporary folder and checks the assets with the Studio server.

**Checks.** Compare two builds by SHA-256. Inspect both archives. Open Studio from the installed
wheel and run the client and browser tests.
