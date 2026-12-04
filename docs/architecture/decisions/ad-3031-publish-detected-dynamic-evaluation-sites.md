# AD-3031 Publish detected dynamic evaluation sites

The TypeScript producer records each detected direct `eval` call as a runtime operation at its
source site. It uses the same reader for ordinary files and admitted assemblies. It also records
the sites of writes that the reader already marks opaque and keeps their unresolved holds.

A scope hold alone does not identify the observed operation. Recording only a nearby write can
omit an `eval` call that has no other write. The producer does not add a new hazard detector.
It still marks the assembled runtime inventory incomplete. A site with no exact anchor remains
incomplete.

The assembly controls check direct and parenthesized `eval` and a plain declaration in both
contexts. They also record the current detection limits for other dynamic forms.
