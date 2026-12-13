# AD-3943: Publish the typed requires cause

## Decision

`RequiresCause` is the one source of the cause of a `complete_requires` violation. It has three
kinds: `undeclared`, `missing_port` and `denied_member`. A denied member carries `type_name` and
`member`. Eval builds the value once. Report serializes it as it is:

- The raw section row `complete_requires` carries `cause`. It replaces the `has_grant` flag.
- The detail row and the finding carry `requires_cause`.
- The finding `cause` holds the text of `RequiresCause::label`. The finding `guidance` holds the
  text of `RequiresCause::fix`. It names the grant to edit and, for a denied member, the type
  and the member to add to `uses`.

CLI, MCP and Studio show these fields. None of them reads the cause back from a text.

## Reason

All 4,194 `REQUIRES` violations of the 5.0 self-check lie on a declared dependency. A denied
member needs a `uses` entry. A missing port needs a port. An undeclared dependency needs a
`requires` entry. One text for all three sends the reader to the wrong edit.

## Alternatives and limit

Parsing `uses:Type.member` out of the symbol was rejected: it is a string match. The symbol string
and the observed binding keep their form. Findings that other rules raise carry no
`requires_cause`. The frame schema `archkeel-core-frame-2` gains the fields and loses `has_grant`.

## Checks

Report tests cover the three kinds. Python tests check the frame rows, the Explorer review (MCP
and Studio answer) and the CLI text. A Studio browser test checks the finding list.
