# AD-3619: Refer to the current Studio paths

**Status.** Proposed.

The Studio move kept the old paths in the publications and the dependency
ports. The collector identifies each TypeScript module by its part and
encoded repository path. The old names match no observed module.

Move the references with the files. Keep each provider, consumer and
permission unchanged. A suffix match could grant access to a different
module in a second source root. Do not use one.

Check the change with a fresh system scan. Review workspace to model
with relationship_review and findings. An import of verification-model
still needs its own decision. A corrected path must not cover it.
