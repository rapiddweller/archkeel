# AD-4062 Limit secrets imports to two modules

**Reason.** `SHELL-ONLY-OUTPUT-MAKES-FILES` checks imports of `secrets`.
An import does not prove that the module creates a file. Studio uses
`secrets.token_hex` for a token that identifies one running instance.

**Architect decision.** Replace that rule with `SHELL-SECRETS-SCOPE`.
Use `exact_sources` for `archkeel.cli.core_output` and
`archkeel.cli.core_explorer_instance`. A child module has no permission.
AD-440 still governs temporary report files.

**Checks.** Run the rule with both imports. Add an import in a third
module and in a child module. Each additional import must fail the rule.
Run the Studio instance and report output tests.
