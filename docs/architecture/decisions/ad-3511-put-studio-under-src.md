# AD-3511: Put Studio under src

**Status.** Proposed.

Studio lives at `src/studio`. Its browser responsibilities, interfaces and
verdicts do not change. The TypeScript scan, build, source archive and CI use
the new path; the Python wheel still ships the generated assets.

The existing system file-size rule still covers all of `src`. The move can
therefore expose findings; it does not narrow the rule. Source identities
include paths, so historical snapshots keep their old identities.
