# AD-3201: Keep Rust re-export origins for symbol rules

Status: accepted.

The compiler binds a written Rust name to its definition. A re-export can give that
definition another name. The model must keep the compiler's definition module and
name when it projects the written site. A target-symbol rule reads that origin as
well as the written name. Otherwise a renamed forbidden symbol can give a false PASS.
The rule selects the site when its target covers the definition module or the module
that publishes the written name.

This applies AD-2260 rules 5 and 12. It uses the compiler's binding, not a second
resolver. When compiler facts are not configured and builds are not allowed, Core
refuses a Rust door rule. When a requested build cannot supply evidence, the affected
rule stays UNKNOWN.

The compiler origin names the definition, not every intermediate re-export. This
change does not claim evidence for intermediate names.

The model test `a_reexport_keeps_its_compiler_origin` checks the projection.
The Rust target-symbol probes check the verdict and the missing-evidence cases.
